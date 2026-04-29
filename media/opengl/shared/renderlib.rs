// Copyright (C) 2026 The Android Open Source Project
//
// Licensed under the Apache License, Version 2.0 (the "License");
// you may not use this file except in compliance with the License.
// You may obtain a copy of the License at
//
//     http://www.apache.org/licenses/LICENSE-2.0
//
// Unless required by applicable law or agreed to in writing, software
// distributed under the License is distributed on an "AS IS" BASIS,
// WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
// See the License for the specific language governing permissions and
// limitations under the License.

//! Sample rendering helpers
//!
//! NOT FOR PRODUCTION USE

use std::{
    collections::HashMap,
    rc::Rc,
    time::{Duration, Instant},
};

use drm::control::{
    atomic::AtomicModeReq,
    connector::{self, State},
    crtc, framebuffer, plane, property, AtomicCommitFlags, Device as ControlDevice, Mode,
    ModeTypeFlags, PlaneType, ResourceHandle, ResourceHandles,
};

use anyhow::{Context, Result};
use drm::Device as BasicDevice;
use gbm::{BufferObjectFlags, Format};
use log::{debug, info, trace, warn};
use samplelibgl as gl;

struct Resolution {
    width: u16,
    height: u16,
}

#[derive(Debug)]
/// drm::Device implementation required by drm/gbm crates.
struct Card(std::fs::File);

impl std::os::unix::io::AsFd for Card {
    fn as_fd(&self) -> std::os::unix::io::BorrowedFd<'_> {
        self.0.as_fd()
    }
}

impl Card {
    fn open(path: &str) -> std::result::Result<Self, std::io::Error> {
        let mut options = std::fs::OpenOptions::new();
        options.read(true);
        options.write(true);
        Ok(Card(options.open(path)?))
    }
}

impl drm::Device for Card {}
impl drm::control::Device for Card {}

/// A holder for DRM and GL framebuffer pair that shares the underlying GPU buffer.
struct Framebuffer {
    device: Rc<gbm::Device<Card>>,
    drm_fb: framebuffer::Handle,
    // DRM framebuffer uses the GBM BO as the underlying storage. Keep a reference
    // to prevent freeing while it's used by the framebuffer.
    // Field order matters here. Fields are dropped in definition order,
    // _gbm_bo needs to be dropped after drm framebuffer handle.
    // Rc, because it's shared between `drm` and `egl` framebuffers.
    _gbm_bo: Rc<gbm::BufferObject<()>>,
    egl_fb: gl::Framebuffer,
}

impl Framebuffer {
    fn new(
        device: Rc<gbm::Device<Card>>,
        egl_display: &gl::Display,
        resolution: &Resolution,
    ) -> Result<Self> {
        let mut flags = BufferObjectFlags::SCANOUT | BufferObjectFlags::RENDERING;
        if !std::env::var("GBM_USE_LINEAR").unwrap_or("".to_owned()).is_empty() {
            info!("GBM_USE_LINEAR set, allocating linear GBM BO");
            flags |= BufferObjectFlags::LINEAR;
        }
        // Rc, because it's reused between DRM and GL
        let gbm_bo = Rc::new(
            device
                .create_buffer_object::<()>(
                    resolution.width.into(),
                    resolution.height.into(),
                    Format::Argb8888,
                    flags,
                )
                .context("failed to create gbm bo")?,
        );

        // depth and bpp arguments to drmModeAdd
        const FRAMEBUFFER_BIT_DEPTH: u8 = 32;
        const FRAMEBUFFER_BITS_PER_PIXEL: u8 = 32;
        let drm_fb = device
            .add_framebuffer(
                gbm_bo.as_ref(),
                FRAMEBUFFER_BIT_DEPTH.into(),
                FRAMEBUFFER_BITS_PER_PIXEL.into(),
            )
            .context("failed to add framebuffer")?;

        let egl_fb = egl_display.create_framebuffer(gbm_bo.clone())?;

        Ok(Self { device, drm_fb, _gbm_bo: gbm_bo, egl_fb })
    }

    fn bind_for_gl(&self) -> Result<()> {
        self.egl_fb.bind()
    }
}

impl Drop for Framebuffer {
    fn drop(&mut self) {
        match self.device.destroy_framebuffer(self.drm_fb) {
            Ok(_) => {}
            Err(e) => warn!("failed to destroy framebuffer {:?}: {:?}", self.drm_fb, e),
        }
    }
}

/// Set of framebuffers used by a single DRM connector.
struct Swapchain {
    framebuffers: [Framebuffer; 2],

    /// Index if the back buffer within the framebuffers array.
    back_idx: usize,
}

impl Swapchain {
    /// Create a new swapchain backed by buffers of given `resolution`,
    /// allocated with `gbm`.
    fn new(
        device: Rc<gbm::Device<Card>>,
        egl_display: &gl::Display,
        resolution: &Resolution,
    ) -> Result<Self> {
        let framebuffers = [
            Framebuffer::new(device.clone(), egl_display, resolution)?,
            Framebuffer::new(device, egl_display, resolution)?,
        ];

        Ok(Self { framebuffers, back_idx: 0 })
    }

    fn back_buffer(&self) -> &Framebuffer {
        &self.framebuffers[self.back_idx]
    }

    /// Swap back/front buffers, return the new front framebuffer that should be
    /// displayed on the screen.
    fn swap_buffers(&mut self) -> framebuffer::Handle {
        let handle = self.framebuffers[self.back_idx].drm_fb;
        self.back_idx = (self.back_idx + 1) % self.framebuffers.len();
        handle
    }
}

/// Get a map of all DRM property handles for each of the plane `handles`.
fn get_drm_property_map(
    drm: &impl drm::control::Device,
    handles: &[plane::Handle],
) -> Result<HashMap<plane::Handle, HashMap<String, property::Handle>>> {
    let map: HashMap<plane::Handle, HashMap<_, _>> = handles
        .iter()
        .map(|&handle| -> Result<_> {
            let props: HashMap<String, property::Handle> = drm
                .get_properties(handle)?
                .as_hashmap(drm)?
                .into_iter()
                .map(|(name, info)| (name, info.handle()))
                .collect();
            Ok((handle, props))
        })
        .collect::<Result<_>>()?;
    Ok(map)
}

/// Check if DRM plane `plane_handle` represents a primary plane for some CRTC.
///
/// `plane_prop_handles` is a map of all property handles for `plane_handle`.
fn is_primary_plane(
    drm: &impl drm::control::Device,
    plane_prop_handles: &HashMap<String, property::Handle>,
    plane_handle: plane::Handle,
) -> bool {
    // drm API doesn't allow getting just one property value, only all of them
    // as a property_handle => value set
    let Some(&type_prop_handle) = plane_prop_handles.get("type") else {
        return false;
    };
    let plane_type = drm
        .get_properties(plane_handle)
        .expect("failed to get plane props")
        .into_iter()
        .filter_map(|(handle, value)| if handle == type_prop_handle { Some(value) } else { None })
        .next()
        .unwrap();
    plane_type == PlaneType::Primary as _
}

/// A connected display and the graphics context needed to render to it.
pub struct Display {
    connector: connector::Handle,
    connector_props: HashMap<String, property::Handle>,

    /// A unique handle identifying this display
    crtc: crtc::Handle,

    crtc_props: HashMap<String, property::Handle>,
    primary_plane: plane::Handle,
    primary_plane_props: HashMap<String, property::Handle>,
    swapchain: Swapchain,
    video_mode: Mode,
}

/// Returns a property_name => property handle
fn get_drm_property_handles<H: ResourceHandle>(
    device: &impl ControlDevice,
    handle: H,
) -> Result<HashMap<String, property::Handle>> {
    let map = device
        .get_properties(handle)
        .context("failed to get properties")?
        .as_hashmap(device)?
        .into_iter()
        .map(|(name, p)| (name, p.handle()))
        .collect();
    Ok(map)
}

fn get_crtc_for_connector(
    device: &impl ControlDevice,
    resources: &ResourceHandles,
    connector_info: &connector::Info,
) -> Result<crtc::Handle> {
    // Each connector needs a CRTC to drive it. Only a subset of CRTCs can
    // be used with each connector - they have to be matched by looking up
    // properties of the connector's encoder.
    let encoder = *connector_info.encoders().first().context("connector has no encoders")?;
    let crtc = *resources
        .filter_crtcs(
            device.get_encoder(encoder).context("failed to get encoder")?.possible_crtcs(),
        )
        .first()
        .context("no possible crtcs")?;
    Ok(crtc)
}

fn get_primary_plane_for_crtc(
    resources: &ResourceHandles,
    primary_planes: &[plane::Info],
    crtc: crtc::Handle,
) -> Result<plane::Handle> {
    let primary_plane = primary_planes
        .iter()
        .find(|p| resources.filter_crtcs(p.possible_crtcs()).contains(&crtc))
        .map(|p| p.handle())
        .context("no primary plane for crtc")?;
    Ok(primary_plane)
}

impl Display {
    fn new(
        device: Rc<gbm::Device<Card>>,
        egl_display: &gl::Display,
        resources: &ResourceHandles,
        primary_planes: &[plane::Info],
        connector: connector::Handle,
    ) -> Result<Self> {
        let connector_info =
            device.get_connector(connector, false).context("failed to get connector")?;
        let crtc = get_crtc_for_connector(device.as_ref(), resources, &connector_info)
            .context("failed to get crtc")?;
        let primary_plane = get_primary_plane_for_crtc(resources, primary_planes, crtc)
            .context("failed to get primary plane")?;

        let connector_props = get_drm_property_handles(device.as_ref(), connector)
            .context("failed to get connector props")?;
        let crtc_props =
            get_drm_property_handles(device.as_ref(), crtc).context("failed to get crtc props")?;
        let primary_plane_props = get_drm_property_handles(device.as_ref(), primary_plane)
            .context("failed to get plane props")?;

        let video_mode = *connector_info
            .modes()
            .iter()
            .find(|mode| mode.mode_type().contains(ModeTypeFlags::PREFERRED))
            .context("connector has no preferred mode")?;

        let resolution = Resolution { width: video_mode.size().0, height: video_mode.size().1 };
        let swapchain = Swapchain::new(device, egl_display, &resolution)
            .context("failed to create swapchain")?;

        Ok(Self {
            connector,
            connector_props,
            crtc,
            crtc_props,
            primary_plane,
            primary_plane_props,
            swapchain,
            video_mode,
        })
    }

    /// Update the `req` to include initializing this display with the preferred video mode.
    fn modeset(&mut self, drm: &impl ControlDevice, req: &mut AtomicModeReq) -> Result<()> {
        let fb = self.swapchain.swap_buffers();
        info!(
            "modeset: connector {:?}, crtc {:?}, plane {:?}, fb {:?}, mode {:?}",
            &self.connector, &self.crtc, &self.primary_plane, &fb, &self.video_mode
        );

        // Assign a CRTC to the connector.
        let (prop_name, prop_val) = ("CRTC_ID", property::Value::CRTC(Some(self.crtc)));
        let prop_id = *self.connector_props.get(prop_name).with_context(|| {
            format!("property {} missing on connector {:?}", prop_name, self.connector)
        })?;
        trace!("connector {:?} prop {} = {:?}", self.connector, prop_name, prop_val);
        req.add_property(self.connector, prop_id, prop_val);

        // crtc props
        let mode_blob = drm
            .create_property_blob(&self.video_mode)
            .context("failed to create mode property blob")?;
        for (prop_name, prop_val) in [
            // Video mode for this CRTC (and therefore, all connectors that use it).
            ("MODE_ID", mode_blob),
            // Mark the CRTC as active.
            ("ACTIVE", property::Value::Boolean(true)),
        ] {
            let prop_id = *self.crtc_props.get(prop_name).with_context(|| {
                format!("property {} missing on crtc {:?}", prop_name, self.crtc)
            })?;
            trace!("crtc {:?} prop {} = {:?}", self.crtc, prop_name, prop_val);
            req.add_property(self.crtc, prop_id, prop_val);
        }

        // plane props
        for (prop_name, prop_val) in [
            // TODO: we have to pass a valid handle for modeset to succeed, but
            // at this point the framebuffer contains uninitialized data so
            // garbage is seen for a single frame. Delaying modeset until after
            // first frame is ready would help.
            // Pixel source for this plane.
            ("FB_ID", property::Value::Framebuffer(Some(fb))),
            // CRTC to pass pixels from this plane to.
            ("CRTC_ID", property::Value::CRTC(Some(self.crtc))),
            // Source rectangle to pull pixems from.
            ("SRC_X", property::Value::UnsignedRange(0)),
            ("SRC_Y", property::Value::UnsignedRange(0)),
            // SRC_W/SRC_H are defined in 16.16 fixed point format, so <<16
            ("SRC_W", property::Value::UnsignedRange(u64::from(self.video_mode.size().0) << 16)),
            ("SRC_H", property::Value::UnsignedRange(u64::from(self.video_mode.size().1) << 16)),
            // Destination rectangle to put pixels to.
            ("CRTC_X", property::Value::UnsignedRange(0)),
            ("CRTC_Y", property::Value::UnsignedRange(0)),
            ("CRTC_W", property::Value::UnsignedRange(self.video_mode.size().0.into())),
            ("CRTC_H", property::Value::UnsignedRange(self.video_mode.size().1.into())),
        ] {
            let prop_id = *self.primary_plane_props.get(prop_name).with_context(|| {
                format!("property {} missing on plane {:?}", prop_name, self.primary_plane)
            })?;
            trace!("plane {:?} prop {} = {:?}", self.primary_plane, prop_name, prop_val);
            req.add_property(self.primary_plane, prop_id, prop_val);
        }

        Ok(())
    }

    /// Bind the OpenGL back buffer of this display for rendering.
    pub fn bind_for_gl(&self) -> Result<()> {
        self.swapchain.back_buffer().bind_for_gl()
    }

    /// Swap back/front buffers for this display. Update `req` to also display
    /// contents of the old back buffer on the screen.
    pub fn page_flip(&mut self, req: &mut AtomicModeReq) -> Result<()> {
        let fb = self.swapchain.swap_buffers();
        let (prop_name, prop_val) = ("FB_ID", property::Value::Framebuffer(Some(fb)));
        let prop_id = *self.primary_plane_props.get(prop_name).with_context(|| {
            format!("property {} missing on plane {:?}", prop_name, self.primary_plane)
        })?;
        trace!("plane {:?} prop {} = {:?}", self.primary_plane, prop_name, prop_val);
        req.add_property(self.primary_plane, prop_id, prop_val);
        Ok(())
    }
}

/// Everything needed to render on any available screen.
pub struct RenderContext {
    /// Connects a display to its corresponding handle
    displays: HashMap<crtc::Handle, Display>,

    /// The rendering device to display to
    device: Rc<gbm::Device<Card>>,
}

impl RenderContext {
    /// initializes the device context
    pub fn new() -> Result<Self> {
        // In case multiple GPUs are available, other /dev/dri/card* devices can be used here.
        let device = Card::open("/dev/dri/card0").context("failed to open drm device")?;
        let device = Rc::new(gbm::Device::new(device).context("failed to create gbm device")?);
        device
            .set_client_capability(drm::ClientCapability::Atomic, true)
            .context("failed to enable atomic capability")?;
        device
            .set_client_capability(drm::ClientCapability::UniversalPlanes, true)
            .context("failed to enable universal planes capability")?;

        let resources = device.resource_handles().context("failed to get resource handles")?;

        // List connected DRM connectors. Each one represents a virtual display.
        let connector_infos: HashMap<connector::Handle, connector::Info> = resources
            .connectors()
            .iter()
            .map(|&h| Ok((h, device.get_connector(h, false).context("failed to get connector")?)))
            .collect::<Result<_>>()?;
        let connected_connectors: Vec<connector::Handle> = connector_infos
            .iter()
            .filter_map(
                |(&handle, info)| {
                    if info.state() != State::Disconnected {
                        Some(handle)
                    } else {
                        None
                    }
                },
            )
            .collect();
        debug!("{} connectors ({} connected):", connector_infos.len(), connected_connectors.len());
        for c in connector_infos.values() {
            debug!("{:?}: {:?}, {:?}", c.handle(), c.state(), c.size());
        }

        // List primary DRM planes. Each DRM CRTC should have one.
        let planes = device.plane_handles().context("failed to list planes")?;
        let planes_props =
            get_drm_property_map(device.as_ref(), &planes).context("failed to get plane props")?;
        let primary_planes: Vec<plane::Info> = planes
            .iter()
            .map(|&p| device.get_plane(p).context("failed to get plane"))
            .collect::<Result<Vec<_>>>()?
            .into_iter()
            .filter(|p| {
                planes_props
                    .get(&p.handle())
                    .map(|props| is_primary_plane(device.as_ref(), props, p.handle()))
                    .unwrap_or(false)
            })
            .collect();

        let gl_display = gl::Display::initialize_default()?;

        // Initialize all displays and set video mode for each.
        let mut displays = HashMap::new();
        let mut req = AtomicModeReq::new();
        for &connector in &connected_connectors {
            let mut display =
                Display::new(device.clone(), &gl_display, &resources, &primary_planes, connector)?;
            display.modeset(device.as_ref(), &mut req)?;
            displays.insert(display.crtc, display);
        }
        device
            .atomic_commit(
                AtomicCommitFlags::PAGE_FLIP_EVENT | AtomicCommitFlags::ALLOW_MODESET,
                req,
            )
            .context("failed to set mode")?;

        Ok(Self { device, displays })
    }

    /// Wait for DRM page flip event, return all CRTCs on which it was detected.
    ///
    /// Receiving the page flip event means the front buffer is no longer in use
    /// and can now be safely used for rendering.
    pub fn wait_for_page_flip(&mut self) -> Result<impl Iterator<Item = crtc::Handle> + use<>> {
        // Page flip events are signaled on the DRM device file descriptor.
        let mut crtcs = Vec::new();
        let mut poll_fds = [rustix::event::PollFd::new(&self.device, rustix::event::PollFlags::IN)];
        trace!("poll {poll_fds:?}");
        let ready_count = rustix::event::poll(
            poll_fds.as_mut(),
            Some(&rustix::event::Timespec { tv_sec: 1, tv_nsec: 0 }),
        )
        .context("poll failed")?;

        if ready_count > 0 && poll_fds[0].revents().contains(rustix::event::PollFlags::IN) {
            let events = self.device.receive_events().context("failed to receive events")?;
            for event in events {
                match event {
                    drm::control::Event::Vblank(e) => {
                        trace!("unhandled vblank event on crtc {:?}", e.crtc)
                    }
                    drm::control::Event::PageFlip(e) => {
                        trace!("page flip on crtc {:?}", e.crtc);
                        crtcs.push(e.crtc)
                    }
                    drm::control::Event::Unknown(e) => {
                        todo!("unhandled unknown event: {:x?}", e)
                    }
                }
            }
        }

        Ok(crtcs.into_iter())
    }
    /// Obtains Display given a context handle
    pub fn get_display(&mut self, handle: &crtc::Handle) -> Option<&mut Display> {
        self.displays.get_mut(handle)
    }

    /// Commit the current offscreen buffer to active page
    pub fn page_flip(&mut self, mode: AtomicModeReq) -> Result<()> {
        self.device
            .atomic_commit(AtomicCommitFlags::PAGE_FLIP_EVENT, mode)
            .context("failed to page flip")
    }
}

/// Helper for the sample rendering lifecycle.
/// Also allows user to add struct data to be accessed
/// by self, avoiding any unsafe global data patterns
/// in samples.
pub trait SampleHelper {
    /// Called before first frame is rendered, but after GL framework init
    fn init(&mut self) -> Result<(), String>;

    /// Called one per frame for rendering output to display
    /// # Arguments
    ///  * `display_id` - a zero-based index indicating which display is
    ///    being rendered to for this frame
    ///  * `frame_idx` - an integer which increments by 1 for every frame
    ///    that is rendered. (Note, this value will overflow so caution
    ///    needed to manage that scenario.)
    fn render_frame(&mut self, display_id: u32, frame_idx: i32);

    /// Called once to destroy / cleanup the sample
    fn cleanup(&mut self) {}

    /// By default an infinite render loop
    /// this must be implemented to trigger application graceful exit.
    fn is_running(&mut self) -> bool {
        true
    }
}

struct SampleRenderState<'a> {
    render_context: RenderContext,
    fps_counters: HashMap<crtc::Handle, framecounter::FpsCounter>,
    last_fps_print: Instant,
    fps_print_interval: Duration,
    frame_function: Option<&'a dyn Fn(u32, i32)>,
    helper: Option<&'a mut dyn SampleHelper>,
}

/// Enumerates all displays and repeatedly calls a frame function
/// for rendering.
///
/// # Arguments
/// * `frame_function` - A function invoked whenever `display_id`'s page flip
///   completes and its back buffer becomes free to use. It should render the
///   next frame to be displayed on `display_id` and return. It will be called
///   with the current `GL_FRAMEBUFFER` bound to `display_id`'s back buffer.
///   After returning, the back buffer will be sent to the display.
///   The function accepts parameters: (display_id: u32, frame_idx: i32) where:
///   - `display_id` - a zero-based index indicating which display is
///     being rendered to for this frame
///   - `frame_idx` - an integer which increments by 1 for every frame
///     that is rendered. (Note, this value will overflow so caution
///     needed to manage that scenario.)
pub fn render_frames(frame_function: &dyn Fn(u32, i32)) -> Result<()> {
    let mut sample_state = SampleRenderState {
        frame_function: Some(frame_function),
        render_context: RenderContext::new().expect("Unable to allocate RenderContext"),
        fps_counters: HashMap::new(),
        last_fps_print: Instant::now(),
        fps_print_interval: Duration::from_secs(3),
        helper: None::<&mut dyn SampleHelper>,
    };

    render_frame_state(&mut sample_state)
}

/// Enumerates all displays and repeatedly calls render_frame() function of
/// the SampleHelper trait for rendering.
///
/// # Arguments
/// * `helper` - See the 'SampleHelper' trait.  This contains methods for
///   managing the lifecycle of a sample application easily. It also allows
///   to encapsulate application data so as to avoid mutating any globals.
pub fn render_frame_helper(helper: &mut dyn SampleHelper) -> Result<()> {
    let mut sample_state = SampleRenderState {
        frame_function: None::<&dyn Fn(u32, i32)>,
        render_context: RenderContext::new().expect("Unable to allocate RenderContext"),
        fps_counters: HashMap::new(),
        last_fps_print: Instant::now(),
        fps_print_interval: Duration::from_secs(3),
        helper: Some(helper),
    };

    render_frame_state(&mut sample_state)
}

fn render_frame_state(sample_state: &mut SampleRenderState) -> Result<()> {
    info!("enter render loop");
    let mut first_frame = true;
    let mut is_running = true;
    let mut frameidx = 1i32;
    while is_running {
        // Render a frame on each display that reports being ready for rendering.
        let ready_crtcs = sample_state.render_context.wait_for_page_flip()?;
        let mut req = AtomicModeReq::new();
        for crtc in ready_crtcs {
            let display =
                sample_state.render_context.displays.get_mut(&crtc).context("uenxpected crtc")?;
            display.bind_for_gl()?;

            if first_frame {
                first_frame = false;
                if let Some(helper) = &mut sample_state.helper {
                    helper.init().expect("SampleHelper::init failed")
                }
            }

            if let Some(ff) = sample_state.frame_function {
                ff(crtc.into(), frameidx);
            }
            if let Some(helper) = &mut sample_state.helper {
                helper.render_frame(crtc.into(), frameidx);
                is_running = helper.is_running();
            }

            display.page_flip(&mut req)?;

            sample_state.fps_counters.entry(display.crtc).or_default().mark_frame();
        }

        // SAFETY: glFinish does not have preconditions.
        unsafe { gl_bindgen::glFinish() };
        sample_state.render_context.page_flip(req)?;

        // Print estimated FPS from time to time.
        let now = Instant::now();
        if now.duration_since(sample_state.last_fps_print) > sample_state.fps_print_interval {
            let mut fps = Vec::new();
            for (crtc, counter) in sample_state.fps_counters.iter_mut() {
                fps.push(format!("{:?}: {}", crtc, counter.current_fps()));
                counter.reset();
            }
            info!("FPS: {fps:?}");
            sample_state.last_fps_print = now;
        }
        frameidx += 1;
    }
    if let Some(helper) = &mut sample_state.helper {
        helper.cleanup()
    }
    Ok(())
}
