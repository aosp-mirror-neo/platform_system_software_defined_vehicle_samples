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
import com.android.sdv.sdvgrpclibrary.SunroofGrpc;
import com.android.sdv.sdvgrpclibrary.SunroofState;
import com.android.sdv.sdvgrpclibrary.SunroofStateResponse;
import com.google.protobuf.Empty;
import google.sdv.gateway.client.SdvGatewayClient;
import google.sdv.gateway.client.UnitType;
import io.grpc.Server;
import io.grpc.stub.StreamObserver;

public class SunroofGrpcServer {
  private static final String TAG = "SunroofGrpcServer";
  private static final String SUNROOF_SERVICE_UNIT_NAME =
      "com-android-sdv-samples-gateway-sunroof-sunroof";
  private final SdvGatewayClient mGatewayClient;
  private final Object mProcessNetworkLock;
  private Server server;

  private Thread shutdownHook = null;

  SunroofGrpcServer(SdvGatewayClient gatewayClient, Object processNetworkLock) {
    mGatewayClient = gatewayClient;
    mProcessNetworkLock = processNetworkLock;
  }

  public void start() {
    new Thread() {
      @Override
      public void run() {
        try {
          UnitType unitType =
              new UnitType("com.android.sdv.samples.gateway", "SunroofServer", "sunroof.Sunroof");

          synchronized (mProcessNetworkLock) {
            server =
                mGatewayClient.createRpcServer(
                    SUNROOF_SERVICE_UNIT_NAME,
                    unitType, // unitType
                    "SUNROOF_GRPC_SERVER_VALUE_HOLDER".getBytes(), // appMetadataValueHolder
                    1, // appMetadataVersion
                    new SunroofGrpcImpl()); // gRpcServerImplementation
          }
          Log.i(TAG, "SunroofService registered through rpcAgent");

          blockUntilShutdown();
        } catch (Exception e) {
          Log.e(TAG, "An exception occurred when setting up the Sunroof gRPC server");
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
            Log.i(TAG, "Shutting down Sunroof gRPC server since JVM is shutting down");
            SunroofGrpcServer.this.stop();
          }
        };
    Runtime.getRuntime().addShutdownHook(shutdownHook);
  }

  public void stop() {
    if (server != null) {
      try {
        mGatewayClient.unregisterRpcServer(SUNROOF_SERVICE_UNIT_NAME);
      } catch (Exception e) {
        Log.e(TAG, "unregisterRpcServer(" + SUNROOF_SERVICE_UNIT_NAME + ") failed", e);
      }
      server.shutdown();
    }
    if (shutdownHook != null) {
      Runtime.getRuntime().removeShutdownHook(shutdownHook);
    }
  }

  private void blockUntilShutdown() throws InterruptedException {
    if (server != null) {
      // Await termination on the main thread since the gRPC library uses daemon threads.
      Log.i(TAG, "Sunroof gRPC server is running until main thread is terminated");
      server.awaitTermination();
    }
  }

  static class SunroofGrpcImpl extends SunroofGrpc.SunroofImplBase {
    private SunroofState currentSunroofState = SunroofState.SUNROOF_STATE_UNKNOWN;

    @Override
    public void getSunroofState(
        Empty empty, StreamObserver<SunroofStateResponse> responseObserver) {
      SunroofState newState = getNextSunroofState(currentSunroofState);
      Log.i(TAG, "New Sunroof state is " + sunroofStateToString(newState));
      currentSunroofState = newState;
      SunroofStateResponse reply =
          SunroofStateResponse.newBuilder().setSunroofState(newState).build();
      responseObserver.onNext(reply);
      responseObserver.onCompleted();
    }

    public SunroofState getNextSunroofState(SunroofState state) {
      int new_state = (state.getNumber() + 1) % SunroofState.SUNROOF_STATE_UNKNOWN.getNumber();
      return SunroofState.values()[new_state];
    }

    private String sunroofStateToString(SunroofState sunroofState) {
      switch (sunroofState) {
        case SUNROOF_STATE_CLOSED:
          return "Closed";
        case SUNROOF_STATE_PARTIALLY_OPEN:
          return "Partially open";
        case SUNROOF_STATE_OPEN:
          return "Open";
        default:
          return "Unknown";
      }
    }
  }
}
