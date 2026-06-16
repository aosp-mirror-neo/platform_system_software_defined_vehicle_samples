/*
 * Copyright (C) 2026 The Android Open Source Project
 *
 * Licensed under the Apache License, Version 2.0 (the "License");
 * you may not use this file except in compliance with the License.
 * You may obtain a copy of the License at
 *
 *     http://www.apache.org/licenses/LICENSE-2.0
 *
 * Unless required by applicable law or agreed to in writing, software
 * distributed under the License is distributed on an "AS IS" BASIS,
 * WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
 * See the License for the specific language governing permissions and
 * limitations under the License.
 */

package com.android.testapp.sdvcarmonitor;

import android.app.Activity;
import android.content.BroadcastReceiver;
import android.content.Context;
import android.content.Intent;
import android.content.IntentFilter;
import android.os.Bundle;
import android.os.RemoteException;
import android.util.Log;
import android.view.View;
import android.widget.Button;
import android.widget.EditText;
import android.widget.TextView;

import com.android.sdv.sample.foo.FooMessage;
import com.android.sdv.sdvgrpclibrary.ClusterGrpc;
import com.android.sdv.sdvgrpclibrary.CreateUserRequest;
import com.android.sdv.sdvgrpclibrary.DrivingState;
import com.android.sdv.sdvgrpclibrary.DrivingStateResponse;
import com.android.sdv.sdvgrpclibrary.HealthCheckState;
import com.android.sdv.sdvgrpclibrary.HealthCheckStateResponse;
import com.android.sdv.sdvgrpclibrary.ListUsersRequest;
import com.android.sdv.sdvgrpclibrary.ListUsersResponse;
import com.android.sdv.sdvgrpclibrary.LowTiresResponse;
import com.android.sdv.sdvgrpclibrary.MirrorPositionAdjust;
import com.android.sdv.sdvgrpclibrary.OilLevel;
import com.android.sdv.sdvgrpclibrary.OnSettingsChangeRequest;
import com.android.sdv.sdvgrpclibrary.RequestSettingsChangeRequest;
import com.android.sdv.sdvgrpclibrary.SelectUserRequest;
import com.android.sdv.sdvgrpclibrary.Setting;
import com.android.sdv.sdvgrpclibrary.SettingWithConstraints;
import com.android.sdv.sdvgrpclibrary.SettingsGroupId;
import com.android.sdv.sdvgrpclibrary.SubscribeToSettingsChangeAndGetSettingsRequest;
import com.android.sdv.sdvgrpclibrary.SubscribeToSettingsChangeAndGetSettingsResponse;
import com.android.sdv.sdvgrpclibrary.TirePosition;
import com.android.sdv.sdvgrpclibrary.TirePressure;
import com.android.sdv.sdvgrpclibrary.TpmsGrpc;
import com.android.sdv.sdvgrpclibrary.TpmsState;
import com.android.sdv.sdvgrpclibrary.TpmsStateResponse;
import com.android.sdv.sdvgrpclibrary.User;
import com.android.sdv.sdvgrpclibrary.UserPreferencesAdminServiceGrpc;
import com.android.sdv.sdvgrpclibrary.UserPreferencesManagementServiceGrpc;

import com.google.errorprone.annotations.FormatMethod;
import com.google.errorprone.annotations.FormatString;
import com.google.protobuf.Empty;

import google.sdv.gateway.client.ClientNotificationType;
import google.sdv.gateway.client.OnMessagesAvailableListener;
import google.sdv.gateway.client.Publisher;
import google.sdv.gateway.client.PublisherUnitMetadata;
import google.sdv.gateway.client.SdvGatewayClient;
import google.sdv.gateway.client.SdvGatewayRuntimeException;
import google.sdv.gateway.client.SdvGatewayStatusCode;
import google.sdv.gateway.client.ServiceUnitChangeEventType;
import google.sdv.gateway.client.ServiceUnitChangeListener;
import google.sdv.gateway.client.ServiceUnitDefinition;
import google.sdv.gateway.client.Subscriber;
import google.sdv.gateway.client.SubscriberDescriptor;
import google.sdv.gateway.client.Subscription;
import google.sdv.gateway.client.SubscriptionNotificationListener;
import google.sdv.gateway.client.SubscriptionNotificationType;
import google.sdv.gateway.client.UnitNameDiscoveryArgs;
import google.sdv.gateway.client.UnitType;

import java.io.ByteArrayInputStream;
import java.io.ByteArrayOutputStream;
import java.io.IOException;
import java.io.InputStream;
import java.io.PrintWriter;
import java.io.StringWriter;
import java.net.HttpURLConnection;
import java.net.URL;
import java.time.LocalTime;
import java.time.format.DateTimeFormatter;
import java.util.ArrayList;
import java.util.Collections;
import java.util.List;
import java.util.Timer;
import java.util.TimerTask;
import java.util.concurrent.Executor;
import java.util.concurrent.Executors;
import java.util.concurrent.ScheduledExecutorService;
import java.util.concurrent.TimeUnit;
import java.util.concurrent.atomic.AtomicBoolean;
import java.util.concurrent.atomic.AtomicInteger;
import java.util.concurrent.atomic.AtomicReference;
import java.util.stream.Collectors;

/**
 * Activity with a simple UI layout that displays the state/result of various car functions as
 * reported by the SDV Connection Manager.
 */
// TODO(b/357818982) Allow the user to select seat position using an EditText box.
// TODO(b/357967604) Allow users to select different user IDs.
public class MainActivity extends Activity {
  private static final String TAG = "SdvCarMonitorTestApp";

  // Full FQINs are needed for interaction with the Car Seat and HVAC services through the User
  // Preferences Service.
  // These suffixes are completed when the app connects to the User Preferences Service and
  // retrieves the vmName (instance name) where it is running.
  private static final String CAR_SEATS_SERVICE_FQIN_SUFFIX =
      ":com.android.sdv.sample.user_preferences.CarSeatsService/default";
  private static final String HVAC_SERVICE_FQIN_SUFFIX =
      ":com.android.sdv.sample.user_preferences.HvacService/default";
  private static final String CAR_SEATS_SETTINGS_GROUP_NAME = "DRIVER_SEAT";
  private static final String SEAT_POSITION = "SEAT_POSITION";
  private static final String HVAC_SETTINGS_GROUP_NAME = "HVAC";
  private static final String TEMPERATURE = "TEMPERATURE";

  private final List<Long> mPossibleCarSeatPositions =
      Collections.unmodifiableList(List.of(1L, 2L, 3L, 4L, 5L));

  private static final int DEFAULT_USER_ID = 1;
  private static final long MIN_HVAC_TEMPERATURE = 16L;
  private static final long MAX_HVAC_TEMPERATURE = 32L;

  private static final String INTERNET_CONNECTIVITY_URL =
      "https://connectivitycheck.gstatic.com/generate_204";

  // Define a unique action string for the broadcast.
  public static final String ACTION_HANDLE_EVENT =
      "com.android.testapp.sdvcarmonitor.ACTION_HANDLE_EVENT";

  private static final String FOO_CORE_SERVICE_UNIT = "com-android-sdv-sample-foo-foo-message-core";
  private static final String FOO_CORE_PACKAGE = "com.android.sdv.sample.foo";
  private static final String FOO_CORE_SERVICE_BUNDLE = "ServiceBundleFoo";

  private static final String FOO_SOMEIP_SERVICE_UNIT =
      "com-android-sdv-sample-foo-foo-message-someip";
  private static final String FOO_SOMEIP_PACKAGE = "com.android.sdv.someip";
  private static final String FOO_SOMEIP_SERVICE_BUNDLE = "SomeIpBroker";

  // Broadcast receiver for Test App events
  private final IntentReceiver mIntentReceiver = new IntentReceiver();

  private final Executor mConfigurationExecutorService = Executors.newSingleThreadExecutor();
  private final Executor mExecutorService = Executors.newSingleThreadExecutor();
  // Use a separate executor for delayed operations because the
  private final ScheduledExecutorService mScheduledExecutorService =
      Executors.newSingleThreadScheduledExecutor();

  // A lock that ensures new sockets are bound to the desired network (SDV-RPC VLAN or the default
  // network). This prevents a race conditions between the internet test and the RPC server/client
  // creation.
  private final Object mProcessNetworkLock = new Object();

  private SdvGatewayClient mGatewayClient;

  private SunroofGrpcServer mSunroofGrpcServer;
  private UserPreferencesGrpcServer mUserPreferencesGrpcServer;
  private boolean mIsGrpcServerReady = false;

  private Timer mTimer;
  private GrpcClient<ClusterGrpc.ClusterBlockingStub> mClusterGrpcClient;
  private GrpcClient<TpmsGrpc.TpmsBlockingStub> mTpmsGrpcClient;
  private GrpcClient<UserPreferencesAdminServiceGrpc.UserPreferencesAdminServiceBlockingStub>
      mUserPreferencesAdminGrpcClient;
  private GrpcClient<
          UserPreferencesManagementServiceGrpc.UserPreferencesManagementServiceBlockingStub>
      mUserPreferencesManagementGrpcClient;

  private String mCarSeatServiceFqin;
  private String mHvacServiceFqin;
  private final AtomicBoolean mIsCarSeatServiceSubscribed = new AtomicBoolean(false);
  private final AtomicBoolean mIsHvacServiceSubscribed = new AtomicBoolean(false);

  private Publisher mTirePressurePublisher;
  private Publisher mMirrorAdjustPublisher;
  private Publisher mFooMessagePublisher;
  private Button mTogglePublisherButton;

  private TextView mVersion;
  private TextView mDrivingState;

  private TextView mTpmsState;
  private TextView mTpmsTiresLow;

  private TextView mHealthCheckResult;
  private Button mPerformHealthCheckRequest;

  private Button mDtSubscriptionToggleButton;
  private TextView mDtNotificationCountText;
  private TextView mTirePressureMessageText;
  private TextView mMirrorAdjustMessageText;
  private TextView mFooMessageDisplay;
  private Button mFooMessageObserverButton;
  private Button mFooMessagePollingButton;
  private String mFooMessagePolledProtoRepresentation;
  private AtomicInteger mDtNotificationCounter;
  private Subscriber<TirePressure> mTirePressureSubscriber;
  private OnMessagesAvailableListener mTirePressureListener;
  private Subscriber<MirrorPositionAdjust> mMirrorAdjustSubscriber;
  private OnMessagesAvailableListener mMirrorAdjustListener;
  private AutoCloseable mFooMessageObserverDiscovery;
  private AtomicReference<Subscription> mFooMessageObserverSubscription = new AtomicReference();
  private AutoCloseable mFooMessagePolledDiscovery;
  private AtomicReference<Subscription> mFooMessagePolledSubscription = new AtomicReference();
  private Timer mFooMessagePollingTimer;
  private Timer mContinuousFooMessageTimer;

  private long mCurrentCarSeatPosition;
  private long mCurrentHvacTemperature;

  private TextView mCarSeatPosition;
  private Button mToggleCarSeatPosition;
  private Timer mUserSettingsUpdateTimer;

  private TextView mHvacTemperature;
  private Button mIncreaseHvacTemperature;
  private Button mDecreaseHvacTemperature;

  private Button mPublishTirePressureMessage;
  private Button mPublishMirrorAdjustMessage;
  private Button mPublishFooMessage;

  private EditText mTirePressureInput;
  private EditText mMirrorAdjustInput;
  private EditText mFooMessageInput;

  private Button mToggleSdvGatewayClient;

  private enum FooMessageSubscriptionMode {
    OBSERVER,
    POLLING
  }

  private FooMessageSubscriptionMode mFooMessageSubscriptionMode =
      FooMessageSubscriptionMode.OBSERVER;

  private enum FooMessagePublicationVariant {
    CORE,
    SOMEIP
  }

  // Specifies which variant of the FooMessage should be subscribed to
  private FooMessagePublicationVariant mFooMessagePublicationVariant =
      FooMessagePublicationVariant.CORE;

  // Specifies the last variant of FooMessage that was subscribed to
  private FooMessagePublicationVariant mFooMessageLatestPublicationVariant =
      FooMessagePublicationVariant.CORE;

  // A POJO to hold information about a service unit, to be used when creating subscribers
  private static class ServiceUnitInfo {
    String packageName;
    String serviceBundleName;
    String serviceUnitName;

    ServiceUnitInfo(String packageName, String serviceBundleName, String serviceUnitName) {
      this.packageName = packageName;
      this.serviceBundleName = serviceBundleName;
      this.serviceUnitName = serviceUnitName;
    }
  }

  @Override
  protected void onCreate(Bundle savedInstanceState) {
    super.onCreate(savedInstanceState);

    setContentView(R.layout.simple_layout);

    mVersion = findViewById(R.id.version);
    mDrivingState = findViewById(R.id.driving_state);
    mTpmsState = findViewById(R.id.tpms_state);
    mTpmsTiresLow = findViewById(R.id.tpms_tires_low);
    mHealthCheckResult = findViewById(R.id.health_check_result);
    mPerformHealthCheckRequest = findViewById(R.id.perform_health_check);
    mDtSubscriptionToggleButton = findViewById(R.id.dt_toggle_subscription);
    mDtNotificationCountText = findViewById(R.id.dt_notification_count);
    mTirePressureMessageText = findViewById(R.id.tire_pressure_last_message);
    mMirrorAdjustMessageText = findViewById(R.id.mirror_adjust_last_message);
    mFooMessageDisplay = findViewById(R.id.foo_message_display);
    mFooMessageObserverButton = findViewById(R.id.foo_message_observer_button);
    mFooMessagePollingButton = findViewById(R.id.foo_message_polling_button);
    mCarSeatPosition = findViewById(R.id.car_seat_position);
    mToggleCarSeatPosition = findViewById(R.id.toggle_car_seat_position);
    mHvacTemperature = findViewById(R.id.hvac_temperature);
    mIncreaseHvacTemperature = findViewById(R.id.increase_hvac_temperature);
    mDecreaseHvacTemperature = findViewById(R.id.decrease_hvac_temperature);

    mTogglePublisherButton = findViewById(R.id.toggle_publishers);
    mPublishTirePressureMessage = findViewById(R.id.publish_tire_pressure);
    mPublishMirrorAdjustMessage = findViewById(R.id.publish_mirror_adjust);
    mPublishFooMessage = findViewById(R.id.publish_foo_message);
    mTirePressureInput = findViewById(R.id.tire_pressure_input);
    mMirrorAdjustInput = findViewById(R.id.mirror_adjust_input);
    mFooMessageInput = findViewById(R.id.foo_message_input);

    mToggleSdvGatewayClient = findViewById(R.id.toggle_sdv_gateway_client);
    mToggleSdvGatewayClient.setOnClickListener(
        new View.OnClickListener() {
          @Override
          public void onClick(View v) {
            if (mGatewayClient == null) {
              startSdvFunctions();
            } else {
              stopSdvFunctions();
            }
          }
        });

    // Start SDV Connection
    startSdvFunctions();

    mToggleCarSeatPosition.setOnClickListener(
        new View.OnClickListener() {
          @Override
          public void onClick(View v) {
            toggleCarSeatPosition();
          }
        });

    mIncreaseHvacTemperature.setOnClickListener(
        new View.OnClickListener() {
          @Override
          public void onClick(View v) {
            increaseHvacTemperature();
          }
        });

    mDecreaseHvacTemperature.setOnClickListener(
        new View.OnClickListener() {
          @Override
          public void onClick(View v) {
            decreaseHvacTemperature();
          }
        });

    registerIntentReceiver();
  }

  private void startSdvFunctions() {
    if (mGatewayClient != null) {
      Log.w(TAG, "starting SDV functions failed: mGatewayClient != null");
      return;
    }
    mGatewayClient = new SdvGatewayClient();
    mGatewayClient.setClientNotificationListener(
        notificationType -> {
          mConfigurationExecutorService.execute(() -> handleClientNotification(notificationType));
        });
    mToggleSdvGatewayClient.setText(getResources().getString(R.string.stop_sdv_gateway_client));

    mIncreaseHvacTemperature.setEnabled(true);
    mDecreaseHvacTemperature.setEnabled(true);
    mToggleCarSeatPosition.setEnabled(true);
    mDtSubscriptionToggleButton.setEnabled(true);
    mPerformHealthCheckRequest.setEnabled(true);
    mTogglePublisherButton.setEnabled(true);

    prepareCommunications();
    startPeriodicInformationRetrieval();
    createAndRunGrpcServers();

    String versionString;
    try {
      versionString = mGatewayClient.getVersion();
    } catch (RemoteException e) {
      logException(e, "Binder call to get version failed");
      versionString = "unknown";
    }
    String versionText = String.format("Version: %s", versionString);
    mVersion.setText(versionText);

    mFooMessageObserverButton.setOnClickListener(
        v -> {
          mFooMessageSubscriptionMode = FooMessageSubscriptionMode.OBSERVER;
          unsubscribeFromFooMessagePolled();
          subscribeToFooMessageObserver();
          mFooMessageObserverButton.setEnabled(false);
          mFooMessagePollingButton.setEnabled(true);
        });

    mFooMessagePollingButton.setOnClickListener(
        v -> {
          mFooMessageSubscriptionMode = FooMessageSubscriptionMode.POLLING;
          unsubscribeFromFooMessageObserver();
          subscribeToFooMessagePolled();
          mFooMessagePollingButton.setEnabled(false);
          mFooMessageObserverButton.setEnabled(true);
        });

    mDtNotificationCounter = new AtomicInteger();
    startSubscribers();

    mPerformHealthCheckRequest.setOnClickListener(
        new View.OnClickListener() {
          @Override
          public void onClick(View v) {
            performHealthCheckRequest();
          }
        });

    mPublishTirePressureMessage.setOnClickListener(
        new View.OnClickListener() {
          @Override
          public void onClick(View v) {
            String inputTirePressureText = mTirePressureInput.getText().toString();
            publishTirePressureMessage(inputTirePressureText);
          }
        });
    mPublishMirrorAdjustMessage.setOnClickListener(
        new View.OnClickListener() {
          @Override
          public void onClick(View v) {
            String inputMirrorAdjustText = mMirrorAdjustInput.getText().toString();
            publishMirrorAdjustMessage(inputMirrorAdjustText);
          }
        });
    mPublishFooMessage.setOnClickListener(
        new View.OnClickListener() {
          @Override
          public void onClick(View v) {
            String inputFooMessageText = mFooMessageInput.getText().toString();
            publishFooMessage(inputFooMessageText);
          }
        });
    startPublishers();
    Log.d(TAG, "start SDV functions done");
  }

  private void stopSdvFunctions() {
    if (mGatewayClient == null) {
      Log.w(TAG, "stopping SDV functions failed: mGatewayClient == null");
      return;
    }
    if (mSunroofGrpcServer != null) {
      mSunroofGrpcServer.stop();
      mSunroofGrpcServer = null;
    }
    if (mUserPreferencesGrpcServer != null) {
      mUserPreferencesGrpcServer.stop();
      mUserPreferencesGrpcServer = null;
    }

    closeGrpcClients();

    stopPublishers();
    stopSubscribers();
    mGatewayClient.close();
    mGatewayClient = null;
    mToggleSdvGatewayClient.setText(getResources().getString(R.string.start_sdv_gateway_client));

    mIncreaseHvacTemperature.setEnabled(false);
    mDecreaseHvacTemperature.setEnabled(false);
    mToggleCarSeatPosition.setEnabled(false);
    mDtSubscriptionToggleButton.setEnabled(false);
    mPerformHealthCheckRequest.setEnabled(false);
    mTogglePublisherButton.setEnabled(false);
    Log.d(TAG, "stop SDV functions done");
  }

  private void startSubscribers() {
    if (mTirePressureSubscriber == null) {
      SubscriberDescriptor<TirePressure> descriptor =
          new SubscriberDescriptor.Builder<TirePressure>()
              .setTopicName("tire-pressure-instances-native-test-app")
              .setMessageName("com.android.sdv.samples.gateway.TirePressure")
              .setParser(TirePressure.parser())
              .build();
      mTirePressureSubscriber = Subscriber.create(mGatewayClient, descriptor);
    }

    if (mTirePressureListener == null) {
      mTirePressureListener = this::readAvailableTirePressureMessages;
      mTirePressureSubscriber.registerOnMessagesAvailableListener(
          mExecutorService, mTirePressureListener);
    }

    if (mMirrorAdjustSubscriber == null) {
      SubscriberDescriptor<MirrorPositionAdjust> descriptor =
          new SubscriberDescriptor.Builder<MirrorPositionAdjust>()
              .setTopicName("mirror-position-adjust-instances-native-test-app")
              .setMessageName("com.android.sdv.samples.gateway.MirrorPositionAdjust")
              .setParser(MirrorPositionAdjust.parser())
              .build();
      mMirrorAdjustSubscriber = Subscriber.create(mGatewayClient, descriptor);
    }

    if (mMirrorAdjustListener == null) {
      mMirrorAdjustListener = this::readAvailableMirrorAdjustMessages;
      mMirrorAdjustSubscriber.registerOnMessagesAvailableListener(
          mExecutorService, mMirrorAdjustListener);
    }

    subscribeToFooMessageObserver();

    if (mFooMessageSubscriptionMode == FooMessageSubscriptionMode.OBSERVER) {
      mFooMessageObserverButton.callOnClick();
    } else {
      mFooMessagePollingButton.callOnClick();
    }
    mDtSubscriptionToggleButton.setText(getResources().getString(R.string.dt_subscriber_stop));
    mDtSubscriptionToggleButton.setOnClickListener(
        new View.OnClickListener() {
          @Override
          public void onClick(View v) {
            stopSubscribers();
          }
        });
  }

  /*
   * Reads all TirePressure messages currently available.
   */
  private void readAvailableTirePressureMessages() {
      if (mTirePressureSubscriber == null) {
          return;
      }
      try {
          final int maxMessages = 10;
          List<TirePressure> messages;
          do {
              messages = mTirePressureSubscriber.readNextMessages(maxMessages);
              for (TirePressure receivedProto : messages) {
                  Log.d(TAG, "Message received: tire pressure = " + receivedProto.getPressure());
                  String protoRepresentation =
                          String.format(
                                  "{\n\tpressure: %d\n} {\n\tlocation: %s\n} ",
                                  receivedProto.getPressure(), receivedProto.getLocation());
                  updateTirePressureMessageText(protoRepresentation);
                  updateDtNotificationCountText(mDtNotificationCounter.incrementAndGet());
              }
          } while (messages.size() == maxMessages);
      } catch (Exception e) {
          String errorMessage = "Error when reading TirePressure messages:";
          logException(e, String.format("%s:%s", errorMessage, e.toString()));
          String protoRepresentation = String.format("%s\n%s", errorMessage, e.toString());
          updateTirePressureMessageText(protoRepresentation);
      }
  }

  /*
   * Reads all MirrorPositionAdjust messages currently available.
   */
  private void readAvailableMirrorAdjustMessages() {
    if (mMirrorAdjustSubscriber == null) {
      return;
    }
    try {
      final int maxMessages = 10;
      List<MirrorPositionAdjust> messages;
      do {
        messages = mMirrorAdjustSubscriber.readNextMessages(maxMessages);
        for (MirrorPositionAdjust receivedProto : messages) {
          Log.d(TAG, "Message received: Mirror adjust = " + receivedProto.getAxis());
          String protoRepresentation =
              String.format(
                  "{\n\taxis: %s\n} {\n\tintensity: %f\n}",
                  receivedProto.getAxis(), receivedProto.getIntensity());
          updateMirrorAdjustMessageText(protoRepresentation);
          updateDtNotificationCountText(mDtNotificationCounter.incrementAndGet());
        }
      } while (messages.size() == maxMessages);
    } catch (Exception e) {
      String errorMessage = "Error when reading MirrorAdjust messages:";
      logException(e, String.format("%s:%s", errorMessage, e.toString()));
      String protoRepresentation = String.format("%s\n%s", errorMessage, e.toString());
      updateMirrorAdjustMessageText(protoRepresentation);
    }
  }

  private void stopSubscribers() {
    if (mTirePressureSubscriber != null) {
      if (mTirePressureListener != null) {
        mTirePressureSubscriber.unregisterOnMessagesAvailableListener(mTirePressureListener);
        mTirePressureListener = null;
      }
      mTirePressureSubscriber.dispose();
      mTirePressureSubscriber = null;
    }
    if (mMirrorAdjustSubscriber != null) {
      if (mMirrorAdjustListener != null) {
        mMirrorAdjustSubscriber.unregisterOnMessagesAvailableListener(mMirrorAdjustListener);
        mMirrorAdjustListener = null;
      }
      mMirrorAdjustSubscriber.dispose();
      mMirrorAdjustSubscriber = null;
    }
    unsubscribeFromFooMessageObserver();
    unsubscribeFromFooMessagePolled();

    mFooMessageObserverButton.setEnabled(false);
    mFooMessagePollingButton.setEnabled(false);
    mDtSubscriptionToggleButton.setText(getResources().getString(R.string.dt_subscriber_start));
    mDtSubscriptionToggleButton.setOnClickListener(
        new View.OnClickListener() {
          @Override
          public void onClick(View v) {
            startSubscribers();
          }
        });
  }

  private ServiceUnitInfo getServiceUnitInfo() {
    String packageName;
    String serviceBundleName;
    String serviceUnitName;
    if (mFooMessagePublicationVariant == FooMessagePublicationVariant.SOMEIP) {
      return new ServiceUnitInfo(
          FOO_SOMEIP_PACKAGE, FOO_SOMEIP_SERVICE_BUNDLE, FOO_SOMEIP_SERVICE_UNIT);
    } else {
      return new ServiceUnitInfo(FOO_CORE_PACKAGE, FOO_CORE_SERVICE_BUNDLE, FOO_CORE_SERVICE_UNIT);
    }
  }

  private void subscribeToFooMessageObserver() {
    if (mFooMessageObserverDiscovery != null) {
      // we already have a listener, check if it is the correct one
      if (mFooMessageLatestPublicationVariant != mFooMessagePublicationVariant) {
        // if we created a listener to a different publication variant, we unsubscribe and remove
        // the listener, before creating a new listener for the currently specified variant
        unsubscribeFromFooMessageObserver();
      } else {
        // we already have a listener for the correct service unit
        return;
      }
    }
    ServiceUnitInfo serviceUnitInfo = getServiceUnitInfo();
    mFooMessageObserverDiscovery =
        subscribeToPublicationWhenAvailable(
            serviceUnitInfo.packageName,
            serviceUnitInfo.serviceBundleName,
            serviceUnitInfo.serviceUnitName,
            mFooMessageObserverSubscription,
            new SubscriptionNotificationListener() {
              @Override
              public void onSubscriptionNotification(
                  Subscription subscription, SubscriptionNotificationType notificationType) {
                if (notificationType != SubscriptionNotificationType.DataAvailable) {
                  closeAndSetSubscription(
                      mFooMessageObserverSubscription, /* newSubscription= */ null);
                  return;
                }
                byte[] content = tryReadMessageFromSubscription(subscription);
                if (content == null) {
                  return;
                }
                String protoRepresentation;
                try {
                  InputStream contentStream = new ByteArrayInputStream(content);
                  FooMessage receivedProto = FooMessage.parseDelimitedFrom(contentStream);
                  Log.d(TAG, "Message received: foo message = " + receivedProto.getValue());
                  protoRepresentation =
                      String.format("{\n\tvalue: %d\n}}", receivedProto.getValue());
                } catch (IOException e) {
                  String errorMessage = "Error when parsing proto:";
                  logException(e, String.format("%s:%s", errorMessage, e.toString()));
                  protoRepresentation = String.format("%s\n%s", errorMessage, e.toString());
                }

                updateFooMessageDisplay("Observer", protoRepresentation);
                updateDtNotificationCountText(mDtNotificationCounter.incrementAndGet());
              }
            });
    Log.i(TAG, "Foo message listener ready");
    // set the latest publication variant to the current one
    mFooMessageLatestPublicationVariant = mFooMessagePublicationVariant;
  }

  private void unsubscribeFromFooMessageObserver() {
    if (mFooMessageObserverDiscovery == null) {
      return;
    }
    try {
      mFooMessageObserverDiscovery.close();
    } catch (Exception e) {
      logException(e, "Failed to close discovery listener");
    }
    mFooMessageObserverDiscovery = null;
    closeAndSetSubscription(mFooMessageObserverSubscription, /* newSubscription= */ null);
  }

  private void subscribeToFooMessagePolled() {
    if (mFooMessagePolledDiscovery != null) {
      // we already have a listener, check if it is the correct one
      if (mFooMessageLatestPublicationVariant != mFooMessagePublicationVariant) {
        // if we created a listener to a different publication variant, we unsubscribe and remove
        // the listener, before creating a new listener for the currently specified variant
        unsubscribeFromFooMessagePolled();
      } else {
        // we already have a listener for the correct service unit
        return;
      }
    }
    ServiceUnitInfo serviceUnitInfo = getServiceUnitInfo();

    mFooMessagePolledDiscovery =
        subscribeToPublicationWhenAvailable(
            serviceUnitInfo.packageName,
            serviceUnitInfo.serviceBundleName,
            serviceUnitInfo.serviceUnitName,
            mFooMessagePolledSubscription,
            null /* manually polling => no notification listener */);

    // set the latest publication variant to the current one
    mFooMessageLatestPublicationVariant = mFooMessagePublicationVariant;
    startPollingFooMessage();
  }

  private void unsubscribeFromFooMessagePolled() {
    stopPollingFooMessage();
    if (mFooMessagePolledDiscovery == null) {
      return;
    }
    try {
      mFooMessagePolledDiscovery.close();
    } catch (Exception e) {
      logException(e, "Failed to close discovery listener");
    }
    mFooMessagePolledDiscovery = null;
    closeAndSetSubscription(mFooMessagePolledSubscription, /* newSubscription= */ null);
  }

  private void startPollingFooMessage() {
    mFooMessagePollingTimer = new Timer();
    TimerTask timerTask =
        new TimerTask() {
          @Override
          public void run() {
            pollFooMessage();
          }
        };

    Log.d(TAG, "Starting foo message polling thread, id = " + Thread.currentThread().getId());
    mFooMessagePollingTimer.scheduleAtFixedRate(timerTask, /*initial delay*/ 0, /*period*/ 100);
  }

  private void stopPollingFooMessage() {
    if (mFooMessagePollingTimer != null) {
      mFooMessagePollingTimer.cancel();
      mFooMessagePollingTimer.purge();
      Log.d(TAG, "Stopping foo message polling thread");
    }
  }

  private byte[] tryReadMessageFromSubscription(Subscription subscription) {
    try {
      return subscription.readMessage();
    } catch (SdvGatewayRuntimeException e) {
      Log.w(
          TAG,
          "Could not readMessage. Status code:"
              + e.getSdvGatewayStatusCode()
              + " Message: "
              + e.getMessage());
      return null;
    }
  }

  private void pollFooMessage() {
    Subscription subscription = mFooMessagePolledSubscription.get();
    LocalTime polledTime = java.time.LocalTime.now();
    DateTimeFormatter formatter = DateTimeFormatter.ofPattern("HH:mm:ss.S");
    String polledTimeString = formatter.format(polledTime);

    if (subscription == null) {
      updateFooMessageDisplay(
          "Polled",
          getResources().getString(R.string.dt_no_message_received)
              + " Last poll: "
              + polledTimeString);
      return;
    }
    byte[] content = tryReadMessageFromSubscription(subscription);
    if (content != null) {
      try {
        InputStream contentStream = new ByteArrayInputStream(content);
        FooMessage receivedProto = FooMessage.parseDelimitedFrom(contentStream);
        Log.d(TAG, "Message received: foo message = " + receivedProto.getValue());
        mFooMessagePolledProtoRepresentation =
            String.format("{\n\tvalue: %d\n}}", receivedProto.getValue());
      } catch (IOException e) {
        String errorMessage = "Error when parsing proto:";
        logException(e, String.format("%s:%s", errorMessage, e.toString()));
        mFooMessagePolledProtoRepresentation = String.format("%s\n%s", errorMessage, e.toString());
      }
    }

    updateFooMessageDisplay(
        "Polled", mFooMessagePolledProtoRepresentation + " Last poll: " + polledTimeString);
  }

  private void startPublishers() {
    if (mTirePressurePublisher == null) {
      mTirePressurePublisher =
          registerPublication(
              "tire-pressure",
              "tire-pressure-instances-car-monitor-app",
              new UnitType("com.android.sdv.samples.gateway", "DtPublisher", "TirePressure"),
              "TIRE_PRESSURE_TOPIC_VALUE_HOLDER".getBytes());
    }

    if (mMirrorAdjustPublisher == null) {
      mMirrorAdjustPublisher =
          registerPublication(
              "mirror-position-adjust",
              "mirror-position-adjust-instances-car-monitor-app",
              new UnitType(
                  "com.android.sdv.samples.gateway", "DtPublisher", "MirrorPositionAdjust"),
              "MIRROR_POSITION_ADJ_VALUE_HOLDER".getBytes());
    }
    if (mFooMessagePublisher == null) {
      mFooMessagePublisher =
          registerPublication(
              /* service unit name */ "com-android-sdv-sample-foo-foo-message-ivi",
              /* topicName= */ "ivi",
              new UnitType("com.android.sdv.sample.foo", "ServiceBundleFoo", "FooMessage"),
              "FOO_MESSAGE_VALUE_HOLDER".getBytes());
    }

    mPublishTirePressureMessage.setEnabled(true);
    mPublishMirrorAdjustMessage.setEnabled(true);
    mPublishFooMessage.setEnabled(true);
    mTogglePublisherButton.setText(getResources().getString(R.string.stop_publishers));
    mTogglePublisherButton.setOnClickListener(
        new View.OnClickListener() {
          @Override
          public void onClick(View v) {
            stopPublishers();
          }
        });
  }

  private void stopPublishers() {
    if (mTirePressurePublisher != null) {
      mTirePressurePublisher.destroyPublication();
      mTirePressurePublisher = null;
    }
    if (mMirrorAdjustPublisher != null) {
      mMirrorAdjustPublisher.destroyPublication();
      mMirrorAdjustPublisher = null;
    }
    if (mFooMessagePublisher != null) {
      mFooMessagePublisher.destroyPublication();
      mFooMessagePublisher = null;
    }

    mPublishTirePressureMessage.setEnabled(false);
    mPublishMirrorAdjustMessage.setEnabled(false);
    mPublishFooMessage.setEnabled(false);
    mTogglePublisherButton.setText(getResources().getString(R.string.start_publishers));
    mTogglePublisherButton.setOnClickListener(
        new View.OnClickListener() {
          @Override
          public void onClick(View v) {
            startPublishers();
          }
        });
  }

  private void handleSettingChange(Setting setting) {
    if (setting.getKey().equals(SEAT_POSITION) && setting.hasEnum()) {
      int newSeatPosition = setting.getEnum();
      mCurrentCarSeatPosition = newSeatPosition;
      updateCarSeatPositionUI(newSeatPosition);
      Log.d(TAG, "Updated car seat position: " + newSeatPosition);
    } else if (setting.getKey().equals(TEMPERATURE) && setting.hasInt64()) {
      long newTemperature = setting.getInt64();
      mCurrentHvacTemperature = newTemperature;
      updateHvacTemperatureUI(newTemperature);
      Log.d(TAG, "Updated HVAC temperature: " + newTemperature);
    }
  }

  private void handleSettingsChangeNotification(OnSettingsChangeRequest request) {
    runOnUiThread(
        () -> {
          if (request.hasSettingsGroupId()) {
            String serviceFqin = request.getSettingsGroupId().getServiceFqin();
            String settingsGroupName = request.getSettingsGroupId().getName();
            Log.d(
                TAG,
                "Received settings change notification: serviceFqin="
                    + serviceFqin
                    + ", settingsGroupName="
                    + settingsGroupName);
            for (Setting setting : request.getActiveSettingsList()) {
              handleSettingChange(setting);
            }
          }
        });
  }

  private void registerIntentReceiver() {
    IntentFilter intentFilter = new IntentFilter(ACTION_HANDLE_EVENT);
    registerReceiver(mIntentReceiver, intentFilter, RECEIVER_EXPORTED);
    Log.d(TAG, "IntentReceiver registered.");
  }

  private void unregisterIntentReceiver() {
    unregisterReceiver(mIntentReceiver);
    Log.d(TAG, "IntentReceiver unregistered.");
  }

  @Override
  protected void onDestroy() {
    super.onDestroy();
    unregisterIntentReceiver();
    stopConnection();
  }

  // Start communicating with SDV.
  // TODO(b/340368616): Add separate textbox to display error message text or modify existing text
  // boxes.
  private void prepareCommunications() {
    final String serviceBundleName = getString(R.string.service_bundle_name);

    try {
      mGatewayClient.initComms(getPackageName(), serviceBundleName);
    } catch (RemoteException e) {
      logException(e, "Binder call to init comms failed");
    } catch (SdvGatewayRuntimeException e) {
      logException(
          e,
          "SDV Gateway initSdvComms failed with error code "
              + e.getSdvGatewayStatusCode()
              + " and msg: "
              + e.getMessage()
              + ", cannot start communication with SDV");
    }

    createGrpcClients();
  }

  // Stop communicating with SDV.
  private void stopConnection() {
    // TODO(b/309861601): Stop connection to gateway.
    // Stop the car monitor thread in a non-blocking way.
    if (mTimer != null) {
      mTimer.cancel();
      mTimer.purge();
      Log.d(TAG, "Stopping car monitor thread");
    }

    closeGrpcClients();
  }

  private void createGrpcClients() {
    closeGrpcClients();

    mClusterGrpcClient = new GrpcClient.Builder<ClusterGrpc.ClusterBlockingStub>()
        .setGatewayClient(mGatewayClient)
        .setProcessNetworkLock(mProcessNetworkLock)
        .setExecutor(mExecutorService)
        .setServiceFullName("com.android.sdv.samples.gateway.cluster.Cluster")
        .setChannelName("com-android-sdv-samples-gateway-cluster-cluster")
        .setStubFactory(managedChannel -> ClusterGrpc.newBlockingStub(managedChannel))
        .build();

    mTpmsGrpcClient = new GrpcClient.Builder<TpmsGrpc.TpmsBlockingStub>()
        .setGatewayClient(mGatewayClient)
        .setProcessNetworkLock(mProcessNetworkLock)
        .setExecutor(mExecutorService)
        .setServiceFullName("com.android.sdv.samples.gateway.tpms.Tpms")
        .setChannelName("com-android-sdv-samples-gateway-tpms-tpms")
        .setStubFactory(managedChannel -> TpmsGrpc.newBlockingStub(managedChannel))
        .build();

    mUserPreferencesAdminGrpcClient =
        new GrpcClient.Builder<
            UserPreferencesAdminServiceGrpc.UserPreferencesAdminServiceBlockingStub>()
        .setGatewayClient(mGatewayClient)
        .setProcessNetworkLock(mProcessNetworkLock)
        .setExecutor(mExecutorService)
        .setServiceFullName("com.android.sdv.user_preferences.UserPreferencesAdminService")
        .setChannelName("com-android-sdv-user-preferences-user-preferences-admin-service")
        .setStubFactory(managedChannel ->
            UserPreferencesAdminServiceGrpc.newBlockingStub(managedChannel))
        .setListener(new GrpcClient.Listener<>() {
          @Override
          public void onConnected(
              UserPreferencesAdminServiceGrpc.UserPreferencesAdminServiceBlockingStub stub,
              String vmName) {
            createIfNotExistentAndSelectUser(stub, DEFAULT_USER_ID);
          }

          @Override
          public void onDisconnected() {}
        })
        .build();

    mUserPreferencesManagementGrpcClient =
        new GrpcClient.Builder<
            UserPreferencesManagementServiceGrpc.UserPreferencesManagementServiceBlockingStub>()
        .setGatewayClient(mGatewayClient)
        .setProcessNetworkLock(mProcessNetworkLock)
        .setExecutor(mExecutorService)
        .setServiceFullName("com.android.sdv.user_preferences.UserPreferencesManagementService")
        .setChannelName("com-android-sdv-user-preferences-user-preferences-management-service")
        .setStubFactory(
            managedChannel ->
                UserPreferencesManagementServiceGrpc.newBlockingStub(managedChannel))
        .setListener(new GrpcClient.Listener<>() {
          @Override
          public void onConnected(
              UserPreferencesManagementServiceGrpc.UserPreferencesManagementServiceBlockingStub
                  stub,
              String vmName) {
            mCarSeatServiceFqin = vmName + CAR_SEATS_SERVICE_FQIN_SUFFIX;
            mHvacServiceFqin = vmName + HVAC_SERVICE_FQIN_SUFFIX;
            mIsCarSeatServiceSubscribed.set(false);
            mIsHvacServiceSubscribed.set(false);
            scheduleGetInitialSettingsAndSubscribe();
          }

          @Override
          public void onDisconnected() {}
        })
        .build();
  }

  private void closeGrpcClients() {
    if (mClusterGrpcClient != null) {
      mClusterGrpcClient.close();
      mClusterGrpcClient = null;
    }
    if (mTpmsGrpcClient != null) {
      mTpmsGrpcClient.close();
      mTpmsGrpcClient = null;
    }
    if (mUserPreferencesAdminGrpcClient != null) {
      mUserPreferencesAdminGrpcClient.close();
      mUserPreferencesAdminGrpcClient = null;
    }
    if (mUserPreferencesManagementGrpcClient != null) {
      mUserPreferencesManagementGrpcClient.close();
      mUserPreferencesManagementGrpcClient = null;
    }
  }

  /**
   * A helper function for AtomicReference<Subscription>.getAndUpdate() to shutdown a Subscription
   * held by AtomicReference (if any), and replace it by a given new subscription (might be null).
   */
  private void closeAndSetSubscription(
      AtomicReference<Subscription> subscriptionHolder, Subscription newSubscription) {
    subscriptionHolder.getAndUpdate(
        (s) -> {
          if (s != null) {
            try {
              s.close();
            } catch (SdvGatewayRuntimeException ex) {
              if (ex.getSdvGatewayStatusCode() != SdvGatewayStatusCode.NOT_FOUND) {
                // Rethrow the exception for unexpected errors.
                throw ex;
              }
              Log.w(TAG, "Subscription not found, stale subscription reference?");
            }
          }
          return newSubscription;
        });
  }

  private Subscription subscribeToPublication(
      String packageName,
      String serviceBundleName,
      String serviceUnitName,
      SubscriptionNotificationListener listener) {
    // Empty VM name is used when there is a single publication with the matching parameters.
    try {
      return mGatewayClient.subscribeToPublicationByName(
          "", packageName, serviceBundleName, serviceUnitName, listener);
    } catch (RemoteException e) {
      logException(e, "Binder call to subscribe to publication failed");
      return null;
    } catch (SdvGatewayRuntimeException e) {
      logException(
          e,
          "Subscribing to DT publication failed with error "
              + e.getSdvGatewayStatusCode()
              + " and msg: "
              + e.getMessage());
      return null;
    }
  }

  private AutoCloseable subscribeToPublicationWhenAvailable(
      String packageName,
      String serviceBundleName,
      String serviceUnitName,
      AtomicReference<Subscription> subscriptionHolder,
      SubscriptionNotificationListener listener) {
    var discoveryArgs =
        new UnitNameDiscoveryArgs(
            /* sdvVmName= */ "", packageName, serviceBundleName, serviceUnitName);
    return mGatewayClient.addListenerForServiceUnitChangeByName(
        discoveryArgs,
        new ServiceUnitChangeListener() {
          @Override
          public void onServiceUnitChanged(
              ServiceUnitChangeEventType eventType, ServiceUnitDefinition serviceUnitDefinition) {
            if (eventType == ServiceUnitChangeEventType.Registered) {
              Log.i(
                  TAG,
                  "Service unit for "
                      + serviceUnitName
                      + " registered, start subscribing to publication");
              closeAndSetSubscription(
                  subscriptionHolder,
                  subscribeToPublication(
                      packageName, serviceBundleName, serviceUnitName, listener));
            } else if (eventType == ServiceUnitChangeEventType.Unregistered) {
              Log.i(
                  TAG,
                  "Service unit for "
                      + serviceUnitName
                      + " unregistered, stop subscribing to publication");
              closeAndSetSubscription(subscriptionHolder, /* newSubscription= */ null);
            }
          }
        });
  }

  private Publisher registerPublication(
      String serviceUnitName, String topicName, UnitType unitType, byte[] valueHolder) {
    final int VERSION = 1;
    final int MAX_MESSAGE_SIZE = 64;
    final int MAX_MESSAGECOUNT = 16;

    Publisher result = null;
    try {
      PublisherUnitMetadata publisherUnitMetadata =
          new PublisherUnitMetadata(VERSION, MAX_MESSAGE_SIZE, MAX_MESSAGECOUNT, valueHolder,
              topicName);
      result =
          mGatewayClient.createPublication(serviceUnitName, unitType, publisherUnitMetadata);
    } catch (RemoteException e) {
      logException(e, "Binder call to register publication failed");
    } catch (SdvGatewayRuntimeException e) {
      logException(
          e,
          "Registering DT publication failed with error "
              + e.getSdvGatewayStatusCode()
              + " and msg: "
              + e.getMessage());
    }
    return result;
  }

  private void publishMessage(Publisher publisher, byte[] message) {
    try {
      publisher.publish(message);
    } catch (SdvGatewayRuntimeException e) {
      logException(
          e,
          "Publish to publication failed with error "
              + e.getSdvGatewayStatusCode()
              + " and msg: "
              + e.getMessage());
    }
  }

  // TODO(b/345749578): Commonize the multi-topic logic
  private void publishTirePressureMessage(String inputTirePressureText) {
    if (mTirePressurePublisher == null) {
      Log.e(TAG, "No active publisher for TirePressure, cannot publish");
      return;
    }
    try {
      TirePressure.Builder messageBuilder = TirePressure.newBuilder();
      try {
        final int tirePressureValue = Integer.parseInt(inputTirePressureText);
        messageBuilder.setPressure(tirePressureValue);
        TirePressure message = messageBuilder.build();
        ByteArrayOutputStream outputStream = new ByteArrayOutputStream();
        message.writeDelimitedTo(outputStream);
        byte[] serializedMessage = outputStream.toByteArray();
        publishMessage(mTirePressurePublisher, serializedMessage);
      } catch (NumberFormatException e) {
        mTirePressureInput.setError("Invalid input. Please enter a number.");
      }

    } catch (IOException e) {
      String errorMessage = "Error when parsing proto:";
      logException(e, String.format("%s:%s", errorMessage, e.toString()));
    }
  }

  private void publishMirrorAdjustMessage(String inputMirrorAdjustText) {
    if (mMirrorAdjustPublisher == null) {
      Log.e(TAG, "No active publisher for MirrorAdjust, cannot publish");
      return;
    }
    try {
      MirrorPositionAdjust.Builder messageBuilder = MirrorPositionAdjust.newBuilder();
      try {
        final float mirrorAdjustIntesityValue = Float.parseFloat(inputMirrorAdjustText);
        messageBuilder.setIntensity(mirrorAdjustIntesityValue);
        MirrorPositionAdjust message = messageBuilder.build();
        ByteArrayOutputStream outputStream = new ByteArrayOutputStream();
        message.writeDelimitedTo(outputStream);
        byte[] serializedMessage = outputStream.toByteArray();
        publishMessage(mMirrorAdjustPublisher, serializedMessage);
      } catch (NumberFormatException e) {
        mMirrorAdjustInput.setError("Invalid input. Please enter a number.");
      }

    } catch (IOException e) {
      String errorMessage = "Error when parsing proto:";
      logException(e, String.format("%s:%s", errorMessage, e.toString()));
    }
  }

  private void publishFooMessage(String inputFooMessageText) {
    if (mFooMessagePublisher == null) {
      Log.e(TAG, "No active publisher for FooMessage, cannot publish");
      return;
    }
    try {
      FooMessage.Builder messageBuilder = FooMessage.newBuilder();
      try {
        final int fooMessageValue = Integer.parseInt(inputFooMessageText);
        messageBuilder.setValue(fooMessageValue);
        FooMessage message = messageBuilder.build();
        ByteArrayOutputStream outputStream = new ByteArrayOutputStream();
        message.writeDelimitedTo(outputStream);
        byte[] serializedMessage = outputStream.toByteArray();
        publishMessage(mFooMessagePublisher, serializedMessage);
      } catch (NumberFormatException e) {
        mFooMessageInput.setError("Invalid input. Please enter a number.");
      }

    } catch (IOException e) {
      String errorMessage = "Error when parsing proto:";
      logException(e, String.format("%s:%s", errorMessage, e.toString()));
    }
  }

  private void startContinuousFooMessage() {
    if (mContinuousFooMessageTimer != null) {
      stopContinuousFooMessage();
    }
    mContinuousFooMessageTimer = new Timer();
    TimerTask timerTask =
        new TimerTask() {
          @Override
          public void run() {
            publishFooMessage("84");
          }
        };
    mContinuousFooMessageTimer.scheduleAtFixedRate(timerTask, 0, 100);
  }

  private void stopContinuousFooMessage() {
    if (mContinuousFooMessageTimer != null) {
      mContinuousFooMessageTimer.cancel();
      mContinuousFooMessageTimer.purge();
      mContinuousFooMessageTimer = null;
    }
  }

  private void handleClientNotification(ClientNotificationType notificationType) {
    Log.i(TAG, "Handling ClientNotificationType: " + notificationType + " starting");
    switch (notificationType) {
      case ClientNotificationType.RpcAvailabilityChanged:
        unregisterAndStopGrpcServers();
        if (mGatewayClient.isProcessBoundToSdvRpcNetworkInterface()) {
          createAndRunGrpcServers();
        }
        createGrpcClients();
        break;
      default:
        break;
    }
    Log.i(TAG, "Handling ClientNotificationType: " + notificationType + " done");
  }

  private void createAndRunGrpcServers() {
    // Create, run, and register the SunroofGrpcServer.
    mSunroofGrpcServer = new SunroofGrpcServer(mGatewayClient, mProcessNetworkLock);
    mSunroofGrpcServer.start();
    // Create, run, and register the UserPreferencesGrpcServer.
    mUserPreferencesGrpcServer =
        new UserPreferencesGrpcServer(
            mGatewayClient,
            mProcessNetworkLock,
            new UserPreferencesGrpcServer.GrpcReadyListener() {
              @Override
              public void onGrpcReady() {
                Log.d(TAG, "UserPreferencesGrpcServer is ready!");
                mIsGrpcServerReady = true;
              }
            },
            new UserPreferencesGrpcServer.SettingsChangeListener() {
              @Override
              public void onSettingsChangeNotification(OnSettingsChangeRequest request) {
                runOnUiThread(
                    () -> {
                      handleSettingsChangeNotification(request);
                    });
              }
            });
    mUserPreferencesGrpcServer.start();
  }

  private void unregisterAndStopGrpcServers() {
    if (mSunroofGrpcServer != null) {
      mSunroofGrpcServer.stop();
      mSunroofGrpcServer = null;
    }
    if (mUserPreferencesGrpcServer != null) {
      mUserPreferencesGrpcServer.stop();
      mUserPreferencesGrpcServer = null;
    }
  }

  private void startPeriodicInformationRetrieval() {
    mTimer = new Timer();
    TimerTask timerTask =
        new TimerTask() {
          @Override
          public void run() {
            // States/values that are retrieved periodically.
            retrieveTirePressure();
            retrieveDrivingState();
          }
        };

    Log.d(TAG, "Starting car monitor thread, id = " + Thread.currentThread().getId());
    mTimer.scheduleAtFixedRate(timerTask, /*delay*/ 1000, /*period*/ 5000);
  }

  private void stopCarSeatAndHvacPolling() {
    if (mUserSettingsUpdateTimer != null) {
      mUserSettingsUpdateTimer.cancel();
      mUserSettingsUpdateTimer = null;
    }
  }

  private void retrieveDrivingState() {
    DrivingState newDrivingState = DrivingState.DRIVING_STATE_UNKNOWN;

    try {
      ClusterGrpc.ClusterBlockingStub stub = mClusterGrpcClient.getStub();
      if (stub == null) {
        Log.w(
            TAG,
            "Client stub is null. Not yet connected to Cluster RPC server or Cluster RPC server is"
                + " not registered.");
      } else {
        DrivingStateResponse drivingStateResponse =
            stub.getDrivingState(Empty.getDefaultInstance());
        newDrivingState = drivingStateResponse.getDrivingState();
      }
    } catch (Exception e) {
      logException(e, "An exception occurred when obtaining driving state " + e.toString());
    }

    Log.d(TAG, "Changing driving state to " + newDrivingState);
    updateDrivingStateText(newDrivingState);
  }

  private void retrieveTirePressure() {
    TpmsState newState = TpmsState.TPMS_STATE_UNKNOWN;
    List<TirePosition> newLowTires = new ArrayList<>();

    try {
      TpmsGrpc.TpmsBlockingStub tpmsStub = mTpmsGrpcClient.getStub();
      if (tpmsStub == null) {
        Log.w(
            TAG,
            "Client stub is null. Not yet connected to TPMS RPC server or TPMS RPC server not"
                + " registered.");
      } else {
        TpmsStateResponse tpmsStateResponse = tpmsStub.getTpmsState(Empty.getDefaultInstance());
        newState = tpmsStateResponse.getTpmsState();

        LowTiresResponse lowTiresResponse = tpmsStub.getLowTires(Empty.getDefaultInstance());
        newLowTires = lowTiresResponse.getTiresList();
      }
    } catch (Exception e) {
      logException(e, "An exception occurred when obtaining tpms state " + e.toString());
    }

    Log.d(TAG, "Changing TpmsState to " + newState);

    updateTpmsText(newState, newLowTires);
  }

  private void performHealthCheckRequest() {
    HealthCheckStateResponse healthCheckResponse = null;
    try {
      ClusterGrpc.ClusterBlockingStub stub = mClusterGrpcClient.getStub();
      if (stub == null) {
        Log.w(
            TAG,
            "Client stub is null. Not yet connected to Cluster RPC server or Cluster RPC server is"
                + " not registered.");
        return;
      }
      healthCheckResponse = stub.getHealthCheckState(Empty.getDefaultInstance());
    } catch (Exception e) {
      logException(e, "An exception occurred when performing health check " + e.toString());
    }

    updateHealthCheckText(healthCheckResponse);
  }

  private void updateDtNotificationCountText(int count) {
    updateStatusText(
        mDtNotificationCountText,
        "Notifications received from Data Tunnel publications: %d",
        count);
  }

  private void updateTirePressureMessageText(String message) {
    updateStatusText(mTirePressureMessageText, "Tire pressure received:\n%s", message);
  }

  private void updateMirrorAdjustMessageText(String message) {
    updateStatusText(mMirrorAdjustMessageText, "Mirror adjust received:\n%s", message);
  }

  private void updateFooMessageDisplay(String mode, String message) {
    updateStatusText(mFooMessageDisplay, "Foo message (%s) received:\n%s", mode, message);
  }

  private void updateDrivingStateText(DrivingState state) {
    if (state == null) return;
    String text;
    switch (state) {
      case DRIVING_STATE_PARK: text = "Parked"; break;
      case DRIVING_STATE_REVERSE: text = "Reverse"; break;
      case DRIVING_STATE_NEUTRAL: text = "Neutral"; break;
      case DRIVING_STATE_DRIVE: text = "Drive"; break;
      case DRIVING_STATE_LOW: text = "Low"; break;
      default: text = "Unknown";
    }
    updateStatusText(mDrivingState, "Driving State: %s", text);
  }

  private void updateTpmsText(TpmsState state, List<TirePosition> lowTires) {
    if (state == null) return;
    updateStatusText(mTpmsState, "Tpms State: %s", tpmsToString(state));
    String lowTiresText =
        lowTires.stream().map(this::tirePositionToString).collect(Collectors.joining(", "));
    updateStatusText(mTpmsTiresLow, "%s", lowTiresText);
  }

  private void updateHealthCheckText(HealthCheckStateResponse state) {
    if (state == null) return;
    StringBuilder builder = new StringBuilder(state.getMessage()).append('\n');
    if (state.getValid()) {
      HealthCheckState hcs = state.getHealthCheckState();
      builder.append("Engine temperature: ").append(hcs.getEngineTemperature())
             .append("\nOil level: ").append(oilLevelToString(hcs.getOilLevel()))
             .append("\nCoolant level: ").append(hcs.getCoolantLevel())
             .append("%\nFuel level: ").append(hcs.getFuelLevel())
             .append("%\n");
    }
    builder.append("End of health check response.\n");
    updateStatusText(mHealthCheckResult, "%s", builder.toString());
  }

  private void updateCarSeatPositionUI(long carSeatPosition) {
    updateStatusText(
        mCarSeatPosition,
        "%s %d",
        getResources().getString(R.string.car_seat_position_prefix),
        carSeatPosition);
  }

  private void updateHvacTemperatureUI(long hvacTemperature) {
    updateStatusText(
        mHvacTemperature,
        "%s %d",
        getResources().getString(R.string.hvac_temperature_prefix),
        hvacTemperature);
  }

  public void createIfNotExistentAndSelectUser(
      UserPreferencesAdminServiceGrpc.UserPreferencesAdminServiceBlockingStub upStub, int userId) {
    if (upStub == null) {
      Log.e(TAG, "Failed to create/select user because gRPC stub is null");
      return;
    }

    try {
      boolean shouldCreateUser = true;
      ListUsersResponse listUsersResponse = upStub.listUsers(ListUsersRequest.getDefaultInstance());
      for (User user : listUsersResponse.getUsersList()) {
        if (user.getId() == userId) {
          Log.d(TAG, "User with ID " + userId + " already exists. Skip user creation.");
          shouldCreateUser = false;
          break;
        }
      }

      if (shouldCreateUser) {
        Log.d(TAG, "Creating/selecting user: " + userId);
        final User newUser =
            User.newBuilder().setId(userId).setFlags(User.UserFlags.DRIVER_VALUE).build();
        CreateUserRequest createUserRequest =
            CreateUserRequest.newBuilder().setUser(newUser).build();
        upStub.createUser(createUserRequest);
        Log.d(TAG, "User created successfully!");
      }

      SelectUserRequest selectUserRequest =
          SelectUserRequest.newBuilder().setUserId(userId).build();
      upStub.selectUser(selectUserRequest);
      Log.d(TAG, "User selected successfully!");
    } catch (Exception e) {
      logException(e, "Error in createIfNotExistentAndSelectUser: " + e.getMessage());
    }
  }

  private void scheduleGetInitialSettingsAndSubscribe() {
    mExecutorService.execute(
        () -> {
          Log.i(TAG, "getInitialSettingsAndSubscribe starting");
          getInitialSettingsAndSubscribe(
              mCarSeatServiceFqin, CAR_SEATS_SETTINGS_GROUP_NAME, mIsCarSeatServiceSubscribed);
          getInitialSettingsAndSubscribe(
              mHvacServiceFqin, HVAC_SETTINGS_GROUP_NAME, mIsHvacServiceSubscribed);
          boolean isDone = (mIsCarSeatServiceSubscribed.get() && mIsHvacServiceSubscribed.get());
          if (!isDone) {
            Log.d(TAG, "re-scheduleing getInitialSettingsAndSubscribe calls");
            var unused =
                mScheduledExecutorService.schedule(
                    () -> scheduleGetInitialSettingsAndSubscribe(), 5, TimeUnit.SECONDS);
          }
          Log.i(TAG, "getInitialSettingsAndSubscribe done");
        });
  }

  private void getInitialSettingsAndSubscribe(
      String serviceFqin, String settingsGroupName, AtomicBoolean isSubscribed) {
    if (isSubscribed.get()) {
      return;
    }

    try {
      SubscribeToSettingsChangeAndGetSettingsRequest request =
          SubscribeToSettingsChangeAndGetSettingsRequest.newBuilder()
              .setSettingsGroupId(
                  SettingsGroupId.newBuilder()
                      .setServiceFqin(serviceFqin)
                      .setName(settingsGroupName)
                      .build())
              .build();

      UserPreferencesManagementServiceGrpc.UserPreferencesManagementServiceBlockingStub stub =
          mUserPreferencesManagementGrpcClient.getStub();
      if (stub == null) {
        Log.w(
            TAG,
            "Client stub is null. Not yet connected to UserPreferencesManagement RPC server or"
                + " UserPreferencesManagement RPC server is not registered.");
        return;
      }

      SubscribeToSettingsChangeAndGetSettingsResponse response =
          stub.subscribeToSettingsChangeAndGetSettings(request);

      for (SettingWithConstraints settingWithConstraints : response.getActiveSettingsList()) {
        handleSettingChange(settingWithConstraints.getSetting());
      }
      isSubscribed.set(true);
    } catch (Exception e) {
      logException(e, "Error getting initial settings: " + e.getMessage());
    }
  }

  public void toggleCarSeatPosition() {
    if (!mIsGrpcServerReady) {
      Log.d(TAG, "gRPC server is not ready yet. Cannot change seat position.");
      return;
    }
    try {
      final long nextPosition = (mCurrentCarSeatPosition % mPossibleCarSeatPositions.size()) + 1;

      Setting setting =
          Setting.newBuilder().setKey(SEAT_POSITION).setEnum((int) nextPosition).build();
      sendCarSeatSettingChangeRequest(setting);

    } catch (Exception e) {
      logException(e, "Error in toggleCarSeatPosition: " + e.getMessage());
    }
  }

  private void sendCarSeatSettingChangeRequest(Setting setting) {
    RequestSettingsChangeRequest request =
        RequestSettingsChangeRequest.newBuilder()
            .setSettingsGroupId(
                SettingsGroupId.newBuilder()
                    .setServiceFqin(mCarSeatServiceFqin)
                    .setName(CAR_SEATS_SETTINGS_GROUP_NAME)
                    .build())
            .addSettings(setting)
            .build();

    UserPreferencesManagementServiceGrpc.UserPreferencesManagementServiceBlockingStub stub =
        mUserPreferencesManagementGrpcClient.getStub();
    if (stub == null) {
      Log.w(
          TAG,
          "Client stub is null. Not yet connected to UserPreferencesManagement RPC server or"
              + " UserPreferencesManagement RPC server is not registered.");
      return;
    }
    stub.requestSettingsChange(request);
  }

  public void increaseHvacTemperature() {
    sendHvacSettingChangeRequest(mCurrentHvacTemperature + 1);
  }

  public void decreaseHvacTemperature() {
    sendHvacSettingChangeRequest(mCurrentHvacTemperature - 1);
  }

  private void sendHvacSettingChangeRequest(long hvacTemperature) {
    if (!mIsGrpcServerReady) {
      Log.d(TAG, "gRPC server is not ready yet. Cannot change HVAC temperature.");
      return;
    }
    if (hvacTemperature < MIN_HVAC_TEMPERATURE) {
      hvacTemperature = MIN_HVAC_TEMPERATURE;
    }
    if (hvacTemperature > MAX_HVAC_TEMPERATURE) {
      hvacTemperature = MAX_HVAC_TEMPERATURE;
    }

    final Setting temperatureSetting =
        Setting.newBuilder().setKey(TEMPERATURE).setInt64(hvacTemperature).build();
    try {
      RequestSettingsChangeRequest request =
          RequestSettingsChangeRequest.newBuilder()
              .setSettingsGroupId(
                  SettingsGroupId.newBuilder()
                      .setServiceFqin(mHvacServiceFqin)
                      .setName(HVAC_SETTINGS_GROUP_NAME)
                      .build())
              .addSettings(temperatureSetting)
              .build();

      UserPreferencesManagementServiceGrpc.UserPreferencesManagementServiceBlockingStub stub =
          mUserPreferencesManagementGrpcClient.getStub();
      if (stub == null) {
        Log.w(
            TAG,
            "Client stub is null. Not yet connected to UserPreferencesManagement RPC server or"
                + " UserPreferencesManagement RPC server is not registered.");
        return;
      }
      stub.requestSettingsChange(request);
    } catch (Exception e) {
      logException(e, "Error sending a sendHvacSettingChangeRequest: " + e.getMessage());
    }
  }

  private String tpmsToString(TpmsState tpmsState) {
    switch (tpmsState) {
      case TPMS_STATE_GOOD:
        return "Good";
      case TPMS_STATE_LOW:
        return "Low";
      default:
        return "Unknown";
    }
  }

  private String tirePositionToString(TirePosition tirePosition) {
    switch (tirePosition) {
      case TIRE_POSITION_FL:
        return "Front Left";
      case TIRE_POSITION_FR:
        return "Front Right";
      case TIRE_POSITION_RL:
        return "Rear Left";
      case TIRE_POSITION_RR:
        return "Rear Right";
      default:
        return "Unknown";
    }
  }

  private String oilLevelToString(OilLevel oilLevel) {
    switch (oilLevel) {
      case OIL_LEVEL_LOW:
        return "low";
      case OIL_LEVEL_MEDIUM:
        return "medium";
      case OIL_LEVEL_MAX:
        return "maximum";
      default:
        return "unknown";
    }
  }

  /**
   * Test internet connectivity to an internet URL doing following steps:
   *
   * <p>1. Unbind the SDV-RPC VLAN, 2. Connect to the internet, 3. Re-bind to the SDV-RPC VLAN.
   *
   * <p>All sockets that were created prior (for example RPC Server, or connections to RPC servers)
   * remain valid and continue to use the network from the time of their creation. Because of the
   * re-bind to the SDV-RPC VLAN, all sockets created after the call completes are bound to SDV-RPC
   * VLAN.
   *
   * <p>The {@link mProcessNetworkLock} was introduced because the network of the process is changed
   * during this call. The lock prevents a race condition with the creation of SDV RPC server/client
   * sockets.
   */
  private void testInternetConnectivityOnDefaultNetwork(String url) {
    synchronized (mProcessNetworkLock) {
      try {
        mGatewayClient.unbindProcessFromSdvRpcNetworkInterface();
      } catch (SdvGatewayRuntimeException e) {
        logException(
            e,
            "SDV Gateway unbindProcessFromSdvRpcNetworkInterface failed with error code "
                + e.getSdvGatewayStatusCode()
                + " and msg: "
                + e.getMessage());
        return;
      }

      HttpURLConnection connection = null;
      try {
        connection = (HttpURLConnection) new URL(url).openConnection();
        connection.setRequestMethod("GET");

        // Set a connection timeout of 5 seconds to prevent infinite waiting.
        connection.setConnectTimeout(5000);
        connection.setReadTimeout(5000);

        connection.connect();
        int responseCode = connection.getResponseCode();
        if (responseCode == HttpURLConnection.HTTP_NO_CONTENT) {
          Log.i(TAG, "HTTP 204. Successfully connected to " + url);
        } else {
          Log.e(TAG, "HTTP " + responseCode + ". Failed to connect to " + url);
        }
      } catch (IOException e) {
        logException(e, "Network error while trying to connect to " + url);
      } finally {
        if (connection != null) {
          connection.disconnect();
        }
      }

      try {
        mGatewayClient.bindProcessToSdvRpcNetworkInterface();
      } catch (SdvGatewayRuntimeException e) {
        logException(
            e,
            "SDV Gateway bindProcessToSdvRpcNetworkInterface failed with error code "
                + e.getSdvGatewayStatusCode()
                + " and msg: "
                + e.getMessage());
      }
    }
  }

  private void setFooPublicationVariant(String publicationVariant) {
    if ("someip".equals(publicationVariant)) {
      mFooMessagePublicationVariant = FooMessagePublicationVariant.SOMEIP;
    } else {
      // Default is CORE
      mFooMessagePublicationVariant = FooMessagePublicationVariant.CORE;
    }
  }

  public void scheduleInternetConnectivityOnDefaultNetworkTest() {
    new Thread(
            new Runnable() {
              @Override
              public void run() {
                testInternetConnectivityOnDefaultNetwork(INTERNET_CONNECTIVITY_URL);
              }
            })
        .start();
  }

  private void logException(Exception e, String msg) {
    Log.e(TAG, msg);
    StringWriter sw = new StringWriter();
    PrintWriter pw = new PrintWriter(sw);
    e.printStackTrace(pw);
    pw.flush();
    Log.e(TAG, String.format("Failed... : %n%s", sw));
  }

  @FormatMethod
  private void updateStatusText(TextView view, @FormatString String format, Object... args) {
    if (view == null) return;
    String text = (args.length == 0) ? format : String.format(format, args);
    Log.d(TAG, text);
    runOnUiThread(() -> view.setText(text));
  }

  // Broadcast receiver to handle events from test framework using adb commands.
  private class IntentReceiver extends BroadcastReceiver {
    private static final String OPERATION_TYPE_KEY = "OPERATION_TYPE";
    private static final String OPERATION_VALUE_KEY = "OPERATION_VALUE";
    private static final String PUBLICATION_VARIANT = "FOO_PUBLICATION_VARIANT";
    private static final String STOP_GATEWAY_OPERATION = "stop_gateway";
    private static final String START_GATEWAY_OPERATION = "start_gateway";
    private static final String TIRE_PRESSURE_OPERATION = "tire_pressure";
    private static final String MIRROR_ADJUST_OPERATION = "mirror_adjust";
    private static final String FOO_MESSAGE_OPERATION = "foo_message";
    private static final String FOO_MESSAGE_USE_OBSERVER_OPERATION = "foo_message_use_observer";
    private static final String FOO_MESSAGE_USE_SUBSCRIBER_OPERATION = "foo_message_use_subscriber";
    private static final String CAR_SEATS_POSITION_OPERATION = "car_seats";
    private static final String HVAC_TEMPERATURE_INCREASE_OPERATION = "hvac_temperature_increase";
    private static final String HVAC_TEMPERATURE_DECREASE_OPERATION = "hvac_temperature_decrease";
    private static final String TEST_INTERNET_CONNECTIVITY_OPERATION = "test_internet_connectivity";
    private static final String START_CONTINUOUS_FOO_MESSAGE_OPERATION =
        "start_continuous_foo_message";
    private static final String STOP_CONTINUOUS_FOO_MESSAGE_OPERATION =
        "stop_continuous_foo_message";

    @Override
    public void onReceive(Context context, Intent intent) {
      Log.d(TAG, "onReceive");
      if (intent != null && ACTION_HANDLE_EVENT.equals(intent.getAction())) {
        String operationType = intent.getStringExtra(OPERATION_TYPE_KEY);
        Log.d(TAG, "Received operationType: " + operationType);
        switch (operationType) {
          case TIRE_PRESSURE_OPERATION:
            String operationValue = intent.getStringExtra(OPERATION_VALUE_KEY);
            publishTirePressureMessage(operationValue);
            break;
          case MIRROR_ADJUST_OPERATION:
            operationValue = intent.getStringExtra(OPERATION_VALUE_KEY);
            publishMirrorAdjustMessage(operationValue);
            break;
          case FOO_MESSAGE_OPERATION:
            operationValue = intent.getStringExtra(OPERATION_VALUE_KEY);
            publishFooMessage(operationValue);
            break;
          case FOO_MESSAGE_USE_OBSERVER_OPERATION:
            String publicationVariant = intent.getStringExtra(PUBLICATION_VARIANT);
            setFooPublicationVariant(publicationVariant);
            mFooMessageObserverButton.callOnClick();
            break;
          case FOO_MESSAGE_USE_SUBSCRIBER_OPERATION:
            publicationVariant = intent.getStringExtra(PUBLICATION_VARIANT);
            setFooPublicationVariant(publicationVariant);
            mFooMessagePollingButton.callOnClick();
            break;
          case CAR_SEATS_POSITION_OPERATION:
            toggleCarSeatPosition();
            break;
          case HVAC_TEMPERATURE_INCREASE_OPERATION:
            increaseHvacTemperature();
            break;
          case HVAC_TEMPERATURE_DECREASE_OPERATION:
            decreaseHvacTemperature();
            break;
          case TEST_INTERNET_CONNECTIVITY_OPERATION:
            scheduleInternetConnectivityOnDefaultNetworkTest();
            break;
          case START_CONTINUOUS_FOO_MESSAGE_OPERATION:
            startContinuousFooMessage();
            break;
          case STOP_CONTINUOUS_FOO_MESSAGE_OPERATION:
            stopContinuousFooMessage();
            break;
          case STOP_GATEWAY_OPERATION:
            stopSdvFunctions();
            break;
          case START_GATEWAY_OPERATION:
            startSdvFunctions();
            break;
          default:
            Log.w(TAG, "Received an operation with unexpected type: " + operationType);
            break;
        }
      } else {
        Log.w(
            TAG,
            "Received an intent with unexpected action: "
                + (intent != null ? intent.getAction() : "null intent"));
      }
    }
  }
}
