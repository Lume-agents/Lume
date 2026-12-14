package com.tulerws.lume.mobile

import android.Manifest
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.content.Context
import android.content.Intent
import android.graphics.Color
import android.content.pm.PackageManager
import android.os.Build
import androidx.core.app.NotificationCompat
import androidx.core.app.NotificationManagerCompat
import androidx.core.content.ContextCompat
import androidx.core.content.edit
import org.json.JSONArray
import org.json.JSONObject
import java.util.Locale

internal class LumeAgentNotifier(context: Context) {
    private val applicationContext = context.applicationContext
    private val state = applicationContext.getSharedPreferences(STATE_STORE, Context.MODE_PRIVATE)

    fun observe(snapshot: JSONObject) {
        synchronized(notificationLock) {
            observeLocked(snapshot)
        }
    }

    fun observeEvents(events: JSONArray?) {
        if (events == null || !LumeNativePreferences.notificationsEnabled(applicationContext)) return
        synchronized(notificationLock) {
            val stored = runCatching { JSONArray(state.getString(USAGE_RESETS, "[]")) }.getOrElse { JSONArray() }
            val seen = linkedSetOf<String>()
            for (index in 0 until stored.length()) stored.optString(index).takeIf(String::isNotBlank)?.let(seen::add)
            var changed = false
            for (index in 0 until events.length()) {
                val event = events.optJSONObject(index) ?: continue
                val notice = LumeUsageReset.notice(
                    event.optString("type"), event.optString("eventId"), event.optLong("occurredAt"),
                    event.optString("agent"), event.optString("windowLabel"), event.optInt("remainingPercent", -1), Locale.getDefault().language,
                    System.currentTimeMillis(),
                ) ?: continue
                if (notice.id !in seen && notifyUsageReset(notice)) {
                    seen.add(notice.id)
                    changed = true
                }
            }
            if (changed) state.edit { putString(USAGE_RESETS, JSONArray(seen.toList().takeLast(200)).toString()) }
        }
    }

    fun clear() {
        synchronized(notificationLock) {
            state.edit {
                remove(STATUSES)
                .remove(PERMISSIONS)
                .remove(QUESTIONS)
                .remove(USAGE_RESETS)
            }
        }
    }

    private fun observeLocked(snapshot: JSONObject) {
        val sessions = snapshot.optJSONArray("sessions") ?: return
        val previous = decodeStatuses(state.getString(STATUSES, null))
        val previousPermissions = decodeStatuses(state.getString(PERMISSIONS, null))
        val previousQuestions = decodeStatuses(state.getString(QUESTIONS, null))
        val current = linkedMapOf<String, String>()
        val currentPermissions = linkedMapOf<String, String>()
        val currentQuestions = linkedMapOf<String, String>()
        for (index in 0 until sessions.length()) {
            val session = sessions.optJSONObject(index) ?: continue
            val id = session.optString("id").takeIf(String::isNotBlank) ?: continue
            val status = session.optString("status")
            current[id] = status
            val permissionId = session
                .optJSONObject("pendingPermission")
                ?.optString("id")
                ?.takeIf(String::isNotBlank)
            if (permissionId != null) {
                currentPermissions[id] = permissionId
            } else if (previousPermissions[id] != null) {
                currentPermissions[id] = previousPermissions.getValue(id)
            }
            val questionId = session
                .optJSONObject("pendingQuestion")
                ?.optString("id")
                ?.takeIf(String::isNotBlank)
            if (questionId != null) {
                currentQuestions[id] = questionId
            } else if (previousQuestions[id] != null) {
                currentQuestions[id] = previousQuestions.getValue(id)
            }
            val isNewPermission = status == "permission_required" &&
                permissionId != null &&
                previousPermissions[id] != permissionId
            val isNewQuestion = status == "waiting_for_input" &&
                questionId != null &&
                previousQuestions[id] != questionId
            val isStatusTransition = status != "permission_required" &&
                previous[id] != null &&
                previous[id] != status
            if (previous.isNotEmpty() && (isNewPermission || isNewQuestion || isStatusTransition)) {
                notifyTransition(session, status, questionId)
            }
        }
        state.edit {
            putString(STATUSES, JSONObject(current as Map<*, *>).toString())
                .putString(PERMISSIONS, JSONObject(currentPermissions as Map<*, *>).toString())
                .putString(QUESTIONS, JSONObject(currentQuestions as Map<*, *>).toString())
        }
    }

    private fun notifyTransition(session: JSONObject, status: String, questionId: String?) {
        if (!LumeNativePreferences.notificationsEnabled(applicationContext)) return
        val pt = Locale.getDefault().language.lowercase().startsWith("pt")
        val body = when (status) {
            "permission_required" -> if (pt) "Precisa de uma decisão de permissão." else "Needs a permission decision."
            "waiting_for_input" -> if (questionId != null) {
                if (pt) "Está esperando a sua resposta." else "Is waiting for your answer."
            } else {
                return
            }
            "completed" -> if (pt) "Terminou uma tarefa." else "Finished a task."
            "failed" -> if (pt) "Relatou um erro." else "Reported an error."
            else -> return
        }
        if (
            Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU &&
            ContextCompat.checkSelfPermission(
                applicationContext,
                Manifest.permission.POST_NOTIFICATIONS,
            ) != PackageManager.PERMISSION_GRANTED
        ) {
            return
        }
        ensureChannel()
        val sessionId = session.optString("id")
        val title = LumeLiveNotificationParser.sessionDisplayName(session)
        val subtitle = LumeLiveNotificationParser.sessionSubtitle(session)
        val detail = if (subtitle.isBlank() || subtitle.equals(title, ignoreCase = true)) {
            body
        } else {
            "$body · $subtitle"
        }
        val avatarSeed = LumeLiveNotificationParser.sessionAvatarSeed(session, sessionId)
        val badgeColor = when (status) {
            "permission_required", "waiting_for_input" -> Color.rgb(229, 155, 58)
            "completed" -> Color.rgb(79, 179, 127)
            "failed" -> Color.rgb(216, 110, 102)
            else -> Color.rgb(91, 166, 232)
        }
        val avatarPx = (48f * applicationContext.resources.displayMetrics.density.coerceAtLeast(1f))
            .toInt()
            .coerceIn(72, 160)
        val avatarBitmap = LumeThreadAvatar.renderBitmap(avatarSeed, avatarPx, badgeColor)

        val notificationKey = "$sessionId:$status:${questionId.orEmpty()}"
        val intent = Intent(applicationContext, MainActivity::class.java)
            .setAction(MainActivity.ACTION_OPEN_SESSION)
            .putExtra(MainActivity.EXTRA_SESSION_ID, sessionId)
            .addFlags(Intent.FLAG_ACTIVITY_CLEAR_TOP or Intent.FLAG_ACTIVITY_SINGLE_TOP)
        val pendingIntent = PendingIntent.getActivity(
            applicationContext,
            notificationId(notificationKey),
            intent,
            PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE,
        )
        val notification = NotificationCompat.Builder(applicationContext, CHANNEL_ID)
            .setSmallIcon(R.drawable.ic_lume_notification)
            .setLargeIcon(avatarBitmap)
            .setColor(Color.rgb(104, 184, 135))
            .setContentTitle(title)
            .setContentText(detail)
            .setStyle(NotificationCompat.BigTextStyle().bigText(detail))
            .setContentIntent(pendingIntent)
            .setAutoCancel(true)
            .setOnlyAlertOnce(true)
            .setPriority(
                if (status == "permission_required") {
                    NotificationCompat.PRIORITY_HIGH
                } else {
                    NotificationCompat.PRIORITY_DEFAULT
                },
            )
            .build()
        NotificationManagerCompat.from(applicationContext)
            .notify(notificationId(notificationKey), notification)
    }

    private fun notifyUsageReset(notice: LumeUsageResetNotice): Boolean {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU &&
            ContextCompat.checkSelfPermission(applicationContext, Manifest.permission.POST_NOTIFICATIONS) != PackageManager.PERMISSION_GRANTED) return false
        ensureChannel()
        val id = notificationId("usage-reset:${notice.id}")
        val intent = Intent(applicationContext, MainActivity::class.java)
            .addFlags(Intent.FLAG_ACTIVITY_CLEAR_TOP or Intent.FLAG_ACTIVITY_SINGLE_TOP)
        val pendingIntent = PendingIntent.getActivity(applicationContext, id, intent, PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE)
        val notification = NotificationCompat.Builder(applicationContext, CHANNEL_ID)
            .setSmallIcon(R.drawable.ic_lume_notification)
            .setColor(Color.rgb(104, 184, 135))
            .setContentTitle("Lume")
            .setContentText(notice.body)
            .setStyle(NotificationCompat.BigTextStyle().bigText(notice.body))
            .setContentIntent(pendingIntent)
            .setAutoCancel(true)
            .setOnlyAlertOnce(true)
            .setPriority(NotificationCompat.PRIORITY_DEFAULT)
            .build()
        return runCatching { NotificationManagerCompat.from(applicationContext).notify(id, notification); true }.getOrDefault(false)
    }

    private fun ensureChannel() {
        val manager = applicationContext.getSystemService(NotificationManager::class.java)
        val channel = NotificationChannel(
            CHANNEL_ID,
            "Agent activity",
            NotificationManager.IMPORTANCE_HIGH,
        ).apply {
            description = "Task completion, usage resets, errors and permission requests"
        }
        manager.createNotificationChannel(channel)
    }

    private fun decodeStatuses(value: String?): Map<String, String> {
        if (value.isNullOrBlank()) return emptyMap()
        val root = runCatching { JSONObject(value) }.getOrNull() ?: return emptyMap()
        return root.keys().asSequence().associateWith(root::optString)
    }

    private fun notificationId(value: String): Int =
        value.fold(17) { result, character ->
            ((result * 31) + character.code) and Int.MAX_VALUE
        }.coerceAtLeast(1)

    private companion object {
        const val CHANNEL_ID = "lume-agent-events"
        const val STATE_STORE = "lume-native-agent-notification-state"
        const val STATUSES = "session-statuses"
        const val PERMISSIONS = "session-permissions"
        const val QUESTIONS = "session-questions"
        const val USAGE_RESETS = "usage-resets"
        val notificationLock = Any()
    }
}
