package com.tulerws.lume.mobile

import android.app.NotificationManager
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.os.Handler
import android.os.Looper
import android.widget.Toast
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.launch
import org.json.JSONObject
import java.util.Locale
import java.util.UUID

/**
 * Handles quick Allow / Deny button taps directly from Android notifications
 * without launching the app UI.
 */
class LumeNotificationActionReceiver : BroadcastReceiver() {
    override fun onReceive(context: Context, intent: Intent) {
        if (intent.action != ACTION_RESOLVE_PERMISSION) return
        val appContext = context.applicationContext
        val computerId = intent.getStringExtra(EXTRA_COMPUTER_ID)?.trim()?.takeIf(String::isNotEmpty)
        val sessionId = intent.getStringExtra(EXTRA_SESSION_ID)?.trim()?.takeIf(String::isNotEmpty) ?: return
        val permissionId = intent.getStringExtra(EXTRA_PERMISSION_ID)?.trim()?.takeIf(String::isNotEmpty) ?: return
        val decision = intent.getStringExtra(EXTRA_DECISION)?.trim()?.takeIf { it in ALLOWED_DECISIONS } ?: return
        val alertNotificationId = intent.getIntExtra(EXTRA_ALERT_NOTIFICATION_ID, 0)

        // Never bypass biometric verification if the user enabled it.
        if (LumeNativePreferences.biometricEnabled(appContext)) {
            val openIntent = Intent(appContext, MainActivity::class.java)
                .setAction(MainActivity.ACTION_OPEN_SESSION)
                .putExtra(MainActivity.EXTRA_SESSION_ID, sessionId)
                .apply { if (computerId != null) putExtra(MainActivity.EXTRA_COMPUTER_ID, computerId) }
                .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_ACTIVITY_CLEAR_TOP or Intent.FLAG_ACTIVITY_SINGLE_TOP)
            runCatching { appContext.startActivity(openIntent) }
            return
        }

        if (alertNotificationId > 0) {
            runCatching {
                appContext.getSystemService(NotificationManager::class.java)?.cancel(alertNotificationId)
            }
        }

        val pendingResult = goAsync()
        receiverScope.launch {
            try {
                val command = JSONObject()
                    .put("requestId", UUID.randomUUID().toString())
                    .put("type", "resolve_permission")
                    .put("sessionId", sessionId)
                    .put("permissionId", permissionId)
                    .put("action", decision)
                val outcome = LumeConnectionRegistry.sendCommand(appContext, computerId, command)
                val pt = Locale.getDefault().language.lowercase().startsWith("pt")
                val feedback = if (outcome.isSuccess) {
                    when (decision) {
                        "deny" -> if (pt) "Permissão negada" else "Permission denied"
                        else -> if (pt) "Permissão concedida" else "Permission allowed"
                    }
                } else {
                    if (pt) "Não foi possível enviar a decisão" else "Could not send permission decision"
                }
                showToast(appContext, feedback)
            } finally {
                pendingResult.finish()
            }
        }
    }

    private fun showToast(context: Context, message: String) {
        Handler(Looper.getMainLooper()).post {
            runCatching { Toast.makeText(context, message, Toast.LENGTH_SHORT).show() }
        }
    }

    companion object {
        const val ACTION_RESOLVE_PERMISSION = "com.tulerws.lume.mobile.action.RESOLVE_PERMISSION"
        const val EXTRA_COMPUTER_ID = "com.tulerws.lume.mobile.extra.COMPUTER_ID"
        const val EXTRA_SESSION_ID = "com.tulerws.lume.mobile.extra.SESSION_ID"
        const val EXTRA_PERMISSION_ID = "com.tulerws.lume.mobile.extra.PERMISSION_ID"
        const val EXTRA_DECISION = "com.tulerws.lume.mobile.extra.DECISION"
        const val EXTRA_ALERT_NOTIFICATION_ID = "com.tulerws.lume.mobile.extra.ALERT_NOTIFICATION_ID"
        private val ALLOWED_DECISIONS = setOf("allow_once", "allow_session", "deny")
        private val receiverScope = CoroutineScope(SupervisorJob() + Dispatchers.IO)
    }
}
