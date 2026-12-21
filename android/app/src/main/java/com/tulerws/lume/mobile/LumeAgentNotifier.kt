package com.tulerws.lume.mobile

import android.Manifest
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.graphics.Color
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

    fun observe(
        snapshot: JSONObject,
        computerId: String = "",
        computerName: String = "",
        showComputerName: Boolean = false,
    ) {
        synchronized(notificationLock) {
            observeLocked(snapshot, computerId, computerName, showComputerName)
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
                val eventType = event.optString("type")
                if (eventType == "scheduled_task") {
                    val eventId = event.optString("eventId").ifBlank {
                        "scheduled:${event.optString("taskId")}:${event.optLong("occurredAt")}"
                    }
                    val seenKey = "scheduled:$eventId"
                    if (seenKey !in seen && notifyScheduledTask(event)) {
                        seen.add(seenKey)
                        changed = true
                    }
                    continue
                }
                val notice = LumeUsageReset.notice(
                    eventType, event.optString("eventId"), event.optLong("occurredAt"),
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

    fun clearComputer(computerId: String) {
        if (computerId.isBlank()) return
        synchronized(notificationLock) {
            val prefix = "$computerId::"
            val statuses = decodeStatuses(state.getString(STATUSES, null)).filterKeys { !it.startsWith(prefix) }
            val perms = decodeStatuses(state.getString(PERMISSIONS, null)).filterKeys { !it.startsWith(prefix) }
            val questions = decodeStatuses(state.getString(QUESTIONS, null)).filterKeys { !it.startsWith(prefix) }
            state.edit {
                putString(STATUSES, JSONObject(statuses as Map<*, *>).toString())
                    .putString(PERMISSIONS, JSONObject(perms as Map<*, *>).toString())
                    .putString(QUESTIONS, JSONObject(questions as Map<*, *>).toString())
            }
        }
    }

    private fun observeLocked(
        snapshot: JSONObject,
        computerId: String,
        computerName: String,
        showComputerName: Boolean,
    ) {
        val sessions = snapshot.optJSONArray("sessions") ?: return
        val prefix = if (computerId.isNotBlank()) "$computerId::" else ""
        val allPrevious = decodeStatuses(state.getString(STATUSES, null))
        val allPreviousPermissions = decodeStatuses(state.getString(PERMISSIONS, null))
        val allPreviousQuestions = decodeStatuses(state.getString(QUESTIONS, null))

        // Preserve entries belonging to other computers when observing one computer's snapshot.
        val nextStatuses = LinkedHashMap<String, String>()
        val nextPermissions = LinkedHashMap<String, String>()
        val nextQuestions = LinkedHashMap<String, String>()
        if (prefix.isNotEmpty()) {
            for ((k, v) in allPrevious) if (!k.startsWith(prefix)) nextStatuses[k] = v
            for ((k, v) in allPreviousPermissions) if (!k.startsWith(prefix)) nextPermissions[k] = v
            for ((k, v) in allPreviousQuestions) if (!k.startsWith(prefix)) nextQuestions[k] = v
        }

        val hadPreviousForComputer = if (prefix.isNotEmpty()) {
            allPrevious.keys.any { it.startsWith(prefix) }
        } else {
            allPrevious.isNotEmpty()
        }

        for (index in 0 until sessions.length()) {
            val session = sessions.optJSONObject(index) ?: continue
            val rawId = session.optString("id").takeIf(String::isNotBlank) ?: continue
            val key = "$prefix$rawId"
            val status = session.optString("status")
            nextStatuses[key] = status
            val permissionObj = session.optJSONObject("pendingPermission")
            val permissionId = permissionObj?.optString("id")?.takeIf(String::isNotBlank)
            if (permissionId != null) {
                nextPermissions[key] = permissionId
            } else if (allPreviousPermissions[key] != null) {
                nextPermissions[key] = allPreviousPermissions.getValue(key)
            }
            val questionId = session
                .optJSONObject("pendingQuestion")
                ?.optString("id")
                ?.takeIf(String::isNotBlank)
            if (questionId != null) {
                nextQuestions[key] = questionId
            } else if (allPreviousQuestions[key] != null) {
                nextQuestions[key] = allPreviousQuestions.getValue(key)
            }
            val isNewPermission = status == "permission_required" &&
                permissionId != null &&
                allPreviousPermissions[key] != permissionId
            val isNewQuestion = status == "waiting_for_input" &&
                questionId != null &&
                allPreviousQuestions[key] != questionId
            val isStatusTransition = status != "permission_required" &&
                allPrevious[key] != null &&
                allPrevious[key] != status
            if (hadPreviousForComputer && (isNewPermission || isNewQuestion || isStatusTransition)) {
                notifyTransition(
                    session = session,
                    status = status,
                    permissionId = permissionId,
                    questionId = questionId,
                    computerId = computerId,
                    computerName = computerName,
                    showComputerName = showComputerName,
                )
            }
        }
        state.edit {
            putString(STATUSES, JSONObject(nextStatuses as Map<*, *>).toString())
                .putString(PERMISSIONS, JSONObject(nextPermissions as Map<*, *>).toString())
                .putString(QUESTIONS, JSONObject(nextQuestions as Map<*, *>).toString())
        }
    }

    private fun notifyTransition(
        session: JSONObject,
        status: String,
        permissionId: String?,
        questionId: String?,
        computerId: String,
        computerName: String,
        showComputerName: Boolean,
    ) {
        if (!LumeNativePreferences.notificationsEnabled(applicationContext)) return
        val language = Locale.getDefault().language
        val pt = language.lowercase().startsWith("pt")
        val pendingPermission = session.optJSONObject("pendingPermission")
        val permissionDetail = LumeLiveNotificationParser.permissionDetail(pendingPermission, language)
        val body = when (status) {
            "permission_required" -> if (permissionDetail.isNotBlank()) {
                permissionDetail
            } else if (pt) {
                "Precisa de uma decisão de permissão."
            } else {
                "Needs a permission decision."
            }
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
        val baseSubtitle = LumeLiveNotificationParser.sessionSubtitle(session)
        val subtitle = if (showComputerName && computerName.isNotBlank()) {
            "$computerName · $baseSubtitle"
        } else {
            baseSubtitle
        }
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

        val notificationKey = "$computerId:$sessionId:$status:${permissionId.orEmpty()}:${questionId.orEmpty()}"
        val notifId = notificationId(notificationKey)
        val intent = Intent(applicationContext, MainActivity::class.java)
            .setAction(MainActivity.ACTION_OPEN_SESSION)
            .putExtra(MainActivity.EXTRA_SESSION_ID, sessionId)
            .apply {
                if (computerId.isNotBlank()) putExtra(MainActivity.EXTRA_COMPUTER_ID, computerId)
            }
            .addFlags(Intent.FLAG_ACTIVITY_CLEAR_TOP or Intent.FLAG_ACTIVITY_SINGLE_TOP)
        val pendingIntent = PendingIntent.getActivity(
            applicationContext,
            notifId,
            intent,
            PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE,
        )
        val builder = NotificationCompat.Builder(applicationContext, CHANNEL_ID)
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

        val capabilities = session.optJSONObject("capabilities")
        val canApprove = capabilities == null || capabilities.optBoolean("canApprove", true)
        if (
            status == "permission_required" &&
            !permissionId.isNullOrBlank() &&
            canApprove &&
            !LumeNativePreferences.biometricEnabled(applicationContext)
        ) {
            val allowPending = LumeLiveNotificationBuilder.permissionActionPendingIntent(
                context = applicationContext,
                requestCode = notificationId("$notificationKey:allow"),
                computerId = computerId,
                sessionId = sessionId,
                permissionId = permissionId,
                decision = "allow_once",
                alertNotificationId = notifId,
            )
            val denyPending = LumeLiveNotificationBuilder.permissionActionPendingIntent(
                context = applicationContext,
                requestCode = notificationId("$notificationKey:deny"),
                computerId = computerId,
                sessionId = sessionId,
                permissionId = permissionId,
                decision = "deny",
                alertNotificationId = notifId,
            )
            builder.addAction(
                0,
                if (pt) "Permitir" else "Allow once",
                allowPending,
            )
            builder.addAction(
                0,
                if (pt) "Negar" else "Deny",
                denyPending,
            )
        }

        NotificationManagerCompat.from(applicationContext).notify(notifId, builder.build())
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

    private fun notifyScheduledTask(event: JSONObject): Boolean {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU &&
            ContextCompat.checkSelfPermission(applicationContext, Manifest.permission.POST_NOTIFICATIONS) != PackageManager.PERMISSION_GRANTED) return false
        ensureChannel()
        val taskName = event.optString("taskName").ifBlank { "Automação" }
        val status = event.optString("status")
        val pt = Locale.getDefault().language.lowercase().startsWith("pt")
        val title = if (status == "failed") {
            if (pt) "Lume · Falha em $taskName" else "Lume · $taskName failed"
        } else {
            "Lume · $taskName"
        }
        val summary = event.optString("summary").ifBlank {
            if (pt) "Tarefa agendada executada." else "Scheduled automation ran."
        }
        val sessionId = event.optString("sessionId").takeIf(String::isNotBlank)
        val eventId = event.optString("eventId").ifBlank { "${event.optString("taskId")}:${event.optLong("occurredAt")}" }
        val id = notificationId("scheduled-task:$eventId")
        val intent = Intent(applicationContext, MainActivity::class.java)
            .apply {
                if (sessionId != null) {
                    setAction(MainActivity.ACTION_OPEN_SESSION)
                    putExtra(MainActivity.EXTRA_SESSION_ID, sessionId)
                }
            }
            .addFlags(Intent.FLAG_ACTIVITY_CLEAR_TOP or Intent.FLAG_ACTIVITY_SINGLE_TOP)
        val pendingIntent = PendingIntent.getActivity(
            applicationContext,
            id,
            intent,
            PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE,
        )
        val notification = NotificationCompat.Builder(applicationContext, CHANNEL_ID)
            .setSmallIcon(R.drawable.ic_lume_notification)
            .setColor(if (status == "failed") Color.rgb(216, 110, 102) else Color.rgb(104, 184, 135))
            .setContentTitle(title)
            .setContentText(summary)
            .setStyle(NotificationCompat.BigTextStyle().bigText(summary))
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
