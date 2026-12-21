package com.tulerws.lume.mobile

import android.content.Context
import androidx.core.content.edit

internal object LumeNativePreferences {
    private const val STORE = "lume-native-monitoring"
    private const val NOTIFICATIONS_ENABLED = "notifications-enabled"
    private const val BACKGROUND_ENABLED = "background-enabled"
    private const val BIOMETRIC_ENABLED = "biometric-enabled"

    fun notificationsEnabled(context: Context): Boolean =
        preferences(context).getBoolean(NOTIFICATIONS_ENABLED, false)

    fun backgroundEnabled(context: Context): Boolean =
        preferences(context).getBoolean(BACKGROUND_ENABLED, false)

    fun biometricEnabled(context: Context): Boolean =
        preferences(context).getBoolean(BIOMETRIC_ENABLED, false)

    fun update(
        context: Context,
        notificationsEnabled: Boolean,
        backgroundEnabled: Boolean,
        biometricEnabled: Boolean? = null,
    ) {
        preferences(context).edit {
            putBoolean(NOTIFICATIONS_ENABLED, notificationsEnabled)
            putBoolean(BACKGROUND_ENABLED, notificationsEnabled && backgroundEnabled)
            if (biometricEnabled != null) {
                putBoolean(BIOMETRIC_ENABLED, biometricEnabled)
            }
        }
    }

    fun setBiometricEnabled(context: Context, enabled: Boolean) {
        preferences(context).edit {
            putBoolean(BIOMETRIC_ENABLED, enabled)
        }
    }

    private fun preferences(context: Context) =
        context.applicationContext.getSharedPreferences(STORE, Context.MODE_PRIVATE)
}
