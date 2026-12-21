package com.tulerws.lume.mobile;

import android.content.Intent;
import android.os.Bundle;
import com.getcapacitor.BridgeActivity;

public class MainActivity extends BridgeActivity {
    public static final String ACTION_OPEN_UPDATE =
        "com.tulerws.lume.mobile.action.OPEN_UPDATE";
    public static final String ACTION_OPEN_SESSION =
        "com.tulerws.lume.mobile.action.OPEN_SESSION";
    public static final String EXTRA_SESSION_ID =
        "com.tulerws.lume.mobile.extra.SESSION_ID";
    public static final String EXTRA_COMPUTER_ID =
        "com.tulerws.lume.mobile.extra.COMPUTER_ID";

    @Override
    public void onCreate(Bundle savedInstanceState) {
        registerPlugin(LumeNativePlugin.class);
        registerPlugin(LumeUpdaterPlugin.class);
        registerPlugin(LumeImagePlugin.class);
        super.onCreate(savedInstanceState);
        UpdateCheckScheduler.schedule(this);
    }

    @Override
    protected void onNewIntent(Intent intent) {
        super.onNewIntent(intent);
        setIntent(intent);
    }
}
