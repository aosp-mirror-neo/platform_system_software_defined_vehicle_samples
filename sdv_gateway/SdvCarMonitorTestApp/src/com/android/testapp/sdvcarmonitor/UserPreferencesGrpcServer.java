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

import android.util.Log;
import com.android.sdv.sdvgrpclibrary.ChangeNotifierGrpc;
import com.android.sdv.sdvgrpclibrary.OnSettingsChangeRequest;
import com.android.sdv.sdvgrpclibrary.OnSettingsChangeResponse;
import google.sdv.gateway.client.SdvGatewayClient;
import google.sdv.gateway.client.UnitType;
import io.grpc.Server;
import io.grpc.stub.StreamObserver;

public class UserPreferencesGrpcServer {
  private static final String TAG = "UserPreferencesGrpcServer";
  private static final String USER_PREFERENCES_IDENTITY_KEY =
      "LIBSDVGATEWAY-7890123456\0\0\0\0\0\0\0\0";
  private static final String USER_PREFERENCES_SERVICE_UNIT_NAME =
      "com-android-sdv-user-preferences-view-change-notifier";
  private final SdvGatewayClient mGatewayClient;
  private final Object mProcessNetworkLock;
  private Server server;

  public interface GrpcReadyListener {
    void onGrpcReady();
  }

  public interface SettingsChangeListener {
    void onSettingsChangeNotification(OnSettingsChangeRequest request);
  }

  private GrpcReadyListener mGrpcReadyListener;
  private SettingsChangeListener mSettingsChangeListener;

  private Thread shutdownHook = null;

  public UserPreferencesGrpcServer(
      SdvGatewayClient gatewayClient,
      Object processNetworkLock,
      GrpcReadyListener grpcReadyListener,
      SettingsChangeListener settingsChangeListener) {
    mGatewayClient = gatewayClient;
    mProcessNetworkLock = processNetworkLock;
    mGrpcReadyListener = grpcReadyListener;
    mSettingsChangeListener = settingsChangeListener;
  }

  class UserPreferencesGrpcImpl extends ChangeNotifierGrpc.ChangeNotifierImplBase {

    @Override
    public void onSettingsChange(
        OnSettingsChangeRequest settingsChangeRequest,
        StreamObserver<OnSettingsChangeResponse> responseObserver) {
      if (mSettingsChangeListener != null) {
        mSettingsChangeListener.onSettingsChangeNotification(settingsChangeRequest);
      } else {
        Log.e(TAG, "SettingsChangeListener is null. Cannot process notification.");
      }
      responseObserver.onNext(OnSettingsChangeResponse.newBuilder().build());
      responseObserver.onCompleted();
    }
  } // UserPreferencesGrpcServerImpl

  public void start() {
    new Thread() {
      @Override
      public void run() {
        try {
          Log.d(TAG, "UserPreferencesGrpcServer thread started");
          UnitType unitType =
              new UnitType(
                  "com.android.sdv.user_preferences",
                  "UserPreferencesServiceBundle",
                  "view.ChangeNotifier");

          synchronized (mProcessNetworkLock) {
            server =
                mGatewayClient.createRpcServer(
                    USER_PREFERENCES_SERVICE_UNIT_NAME,
                    unitType, // unitType
                    "USERPRF_GRPC_SERVER_VALUE_HOLDER".getBytes(), // appMetadataValueHolder
                    1, // appMetadataVersion
                    new UserPreferencesGrpcImpl()); // gRpcServerImplementation
          }
          Log.i(TAG, "UserPreferencesGrpcService registered");

          if (mGrpcReadyListener != null) {
            mGrpcReadyListener.onGrpcReady();
          }

          blockUntilShutdown();
        } catch (Exception e) {
          Log.e(TAG, "Error setting up UserPreferencesGrpcServer", e);
          Log.e(TAG, e.toString());
          if (e.getMessage() != null) {
            Log.e(TAG, e.getMessage());
          }
        }
      }
    }.start();

    shutdownHook =
        new Thread() {
          @Override
          public void run() {
            Log.i(TAG, "Shutting down UserPreferences gRPC server");
            UserPreferencesGrpcServer.this.stop();
          }
        };
    Runtime.getRuntime().addShutdownHook(shutdownHook);
  }

  public void stop() {
    if (server != null) {
      try {
        mGatewayClient.unregisterRpcServer(USER_PREFERENCES_SERVICE_UNIT_NAME);
      } catch (Exception e) {
        Log.e(TAG, "unregisterRpcServer(" + USER_PREFERENCES_SERVICE_UNIT_NAME + ") failed", e);
      }
      server.shutdown();
    }
    if (shutdownHook != null) {
      Runtime.getRuntime().removeShutdownHook(shutdownHook);
    }
  }

  private void blockUntilShutdown() throws InterruptedException {
    if (server != null) {
      Log.i(TAG, "UserPreferences gRPC server running until main thread is terminated");
      server.awaitTermination();
    }
  }
}
