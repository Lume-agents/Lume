package com.tulerws.lume.mobile

import android.app.Notification
import android.app.PendingIntent
import android.content.Context
import android.content.Intent
import android.graphics.Color
import android.view.View
import android.widget.RemoteViews
import androidx.core.app.NotificationCompat
import androidx.core.content.ContextCompat
import java.util.Locale

internal object LumeLiveNotificationBuilder {
    private val collapsedAvatarIds = intArrayOf(
        R.id.collapsed_avatar_0,
        R.id.collapsed_avatar_1,
        R.id.collapsed_avatar_2,
    )

    private data class RowIds(
        val container: Int,
        val avatar: Int,
        val name: Int,
        val subtitle: Int,
        val badge: Int,
        val actionsBar: Int,
        val permSummary: Int,
        val allowBtn: Int,
        val denyBtn: Int,
    )

    private val expandedRows = listOf(
        RowIds(
            R.id.agent_row_0, R.id.agent_avatar_0, R.id.agent_name_0, R.id.agent_sub_0, R.id.agent_badge_0,
            R.id.agent_actions_0, R.id.agent_perm_summary_0, R.id.agent_allow_0, R.id.agent_deny_0,
        ),
        RowIds(
            R.id.agent_row_1, R.id.agent_avatar_1, R.id.agent_name_1, R.id.agent_sub_1, R.id.agent_badge_1,
            R.id.agent_actions_1, R.id.agent_perm_summary_1, R.id.agent_allow_1, R.id.agent_deny_1,
        ),
        RowIds(
            R.id.agent_row_2, R.id.agent_avatar_2, R.id.agent_name_2, R.id.agent_sub_2, R.id.agent_badge_2,
            R.id.agent_actions_2, R.id.agent_perm_summary_2, R.id.agent_allow_2, R.id.agent_deny_2,
        ),
        RowIds(
            R.id.agent_row_3, R.id.agent_avatar_3, R.id.agent_name_3, R.id.agent_sub_3, R.id.agent_badge_3,
            R.id.agent_actions_3, R.id.agent_perm_summary_3, R.id.agent_allow_3, R.id.agent_deny_3,
        ),
    )

    fun build(
        context: Context,
        channelId: String,
        notificationId: Int,
        model: LiveNotificationModel,
    ): Notification {
        val density = context.resources.displayMetrics.density.coerceAtLeast(1f)
        val collapsedAvatarPx = (34f * density).toInt().coerceIn(48, 128)
        val expandedAvatarPx = (36f * density).toInt().coerceIn(54, 144)
        val pt = Locale.getDefault().language.lowercase().startsWith("pt")

        val dotDrawable = when {
            !model.isOnline -> R.drawable.bg_notif_dot_offline
            model.hasAttention -> R.drawable.bg_notif_dot_attention
            else -> R.drawable.bg_notif_dot_live
        }

        // --- Collapsed view ---
        val collapsed = RemoteViews(context.packageName, R.layout.lume_notification_live_collapsed)
        collapsed.setImageViewResource(R.id.collapsed_dot, dotDrawable)
        collapsed.setTextViewText(R.id.collapsed_title, model.headline)
        collapsed.setTextViewText(R.id.collapsed_subtitle, model.summary)

        if (model.agents.isNotEmpty()) {
            collapsed.setViewVisibility(R.id.collapsed_avatars, View.VISIBLE)
            val maxAvatars = if (model.totalActive > 3) 2 else 3
            for (index in collapsedAvatarIds.indices) {
                val viewId = collapsedAvatarIds[index]
                val agent = model.agents.getOrNull(index)
                if (agent != null && index < maxAvatars) {
                    collapsed.setViewVisibility(viewId, View.VISIBLE)
                    collapsed.setImageViewBitmap(
                        viewId,
                        LumeThreadAvatar.renderBitmap(agent.seed, collapsedAvatarPx, badgeColorFor(agent.kind)),
                    )
                } else {
                    collapsed.setViewVisibility(viewId, View.GONE)
                }
            }
            val overflow = model.totalActive - maxAvatars
            if (overflow > 0) {
                collapsed.setViewVisibility(R.id.collapsed_overflow, View.VISIBLE)
                collapsed.setTextViewText(R.id.collapsed_overflow, "+$overflow")
            } else {
                collapsed.setViewVisibility(R.id.collapsed_overflow, View.GONE)
            }
        } else {
            collapsed.setViewVisibility(R.id.collapsed_avatars, View.GONE)
        }

        // --- Expanded view ---
        val expanded = RemoteViews(context.packageName, R.layout.lume_notification_live_expanded)
        expanded.setImageViewResource(R.id.expanded_dot, dotDrawable)
        expanded.setTextViewText(R.id.expanded_title, model.headline)
        expanded.setTextViewText(R.id.expanded_connection, model.connectionBadge)
        expanded.setViewVisibility(
            R.id.expanded_progress,
            if (model.hasRunning && model.isOnline) View.VISIBLE else View.GONE,
        )

        val runningTextColor = ContextCompat.getColor(context, R.color.notif_pill_running_text)
        val attentionTextColor = ContextCompat.getColor(context, R.color.notif_pill_attention_text)
        val allowLabel = if (pt) "Permitir" else "Allow"
        val denyLabel = if (pt) "Negar" else "Deny"
        val fallbackPermPrompt = if (pt) "Aprovar ação?" else "Approve action?"

        // Cap visible rows to 3 when permission action bars are visible so DecoratedCustomViewStyle never clips.
        val hasAnyQuickAction = model.agents.take(expandedRows.size).any { it.canQuickApprove }
        val maxVisibleRows = if (hasAnyQuickAction) 3 else expandedRows.size

        if (model.agents.isEmpty()) {
            expanded.setViewVisibility(R.id.expanded_idle_summary, View.VISIBLE)
            expanded.setTextViewText(R.id.expanded_idle_summary, model.summary)
            for (row in expandedRows) {
                expanded.setViewVisibility(row.container, View.GONE)
            }
            expanded.setViewVisibility(R.id.expanded_more, View.GONE)
        } else {
            expanded.setViewVisibility(R.id.expanded_idle_summary, View.GONE)
            for (index in expandedRows.indices) {
                val row = expandedRows[index]
                val agent = if (index < maxVisibleRows) model.agents.getOrNull(index) else null
                if (agent == null) {
                    expanded.setViewVisibility(row.container, View.GONE)
                    continue
                }
                expanded.setViewVisibility(row.container, View.VISIBLE)
                expanded.setImageViewBitmap(
                    row.avatar,
                    LumeThreadAvatar.renderBitmap(agent.seed, expandedAvatarPx, badgeColorFor(agent.kind)),
                )
                expanded.setTextViewText(row.name, agent.name)
                expanded.setTextViewText(row.subtitle, agent.subtitle)
                expanded.setTextViewText(row.badge, agent.badgeText)
                val isAttention = agent.kind != LiveAgentKind.RUNNING
                expanded.setInt(
                    row.badge,
                    "setBackgroundResource",
                    if (isAttention) R.drawable.bg_notif_pill_attention else R.drawable.bg_notif_pill_running,
                )
                expanded.setTextColor(row.badge, if (isAttention) attentionTextColor else runningTextColor)
                expanded.setOnClickPendingIntent(
                    row.container,
                    sessionPendingIntent(context, notificationId + 10 + index, agent.id, agent.computerId),
                )

                if (agent.canQuickApprove && agent.permissionId.isNotEmpty()) {
                    expanded.setViewVisibility(row.actionsBar, View.VISIBLE)
                    expanded.setTextViewText(
                        row.permSummary,
                        agent.permissionSummary.ifBlank { fallbackPermPrompt },
                    )
                    expanded.setTextViewText(row.allowBtn, allowLabel)
                    expanded.setTextViewText(row.denyBtn, denyLabel)
                    expanded.setOnClickPendingIntent(
                        row.allowBtn,
                        permissionActionPendingIntent(
                            context = context,
                            requestCode = notificationId + 100 + index * 2,
                            computerId = agent.computerId,
                            sessionId = agent.id,
                            permissionId = agent.permissionId,
                            decision = "allow_once",
                        ),
                    )
                    expanded.setOnClickPendingIntent(
                        row.denyBtn,
                        permissionActionPendingIntent(
                            context = context,
                            requestCode = notificationId + 101 + index * 2,
                            computerId = agent.computerId,
                            sessionId = agent.id,
                            permissionId = agent.permissionId,
                            decision = "deny",
                        ),
                    )
                } else {
                    expanded.setViewVisibility(row.actionsBar, View.GONE)
                }
            }
            val extra = model.totalActive - maxVisibleRows
            if (extra > 0) {
                expanded.setViewVisibility(R.id.expanded_more, View.VISIBLE)
                val label = if (pt) {
                    if (extra == 1) "+1 outro agente ativo · toque para ver" else "+$extra outros agentes ativos · toque para ver"
                } else {
                    if (extra == 1) "+1 more active agent · tap to open" else "+$extra more active agents · tap to open"
                }
                expanded.setTextViewText(R.id.expanded_more, label)
            } else {
                expanded.setViewVisibility(R.id.expanded_more, View.GONE)
            }
        }

        val rootIntent = Intent(context, MainActivity::class.java)
            .addFlags(Intent.FLAG_ACTIVITY_CLEAR_TOP or Intent.FLAG_ACTIVITY_SINGLE_TOP)
        val rootPending = PendingIntent.getActivity(
            context,
            notificationId,
            rootIntent,
            PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE,
        )

        return NotificationCompat.Builder(context, channelId)
            .setSmallIcon(R.drawable.ic_lume_notification)
            .setColor(Color.rgb(104, 184, 135))
            .setContentTitle(model.headline)
            .setContentText(model.summary)
            .setStyle(NotificationCompat.DecoratedCustomViewStyle())
            .setCustomContentView(collapsed)
            .setCustomBigContentView(expanded)
            .setContentIntent(rootPending)
            .setOngoing(true)
            .setOnlyAlertOnce(true)
            .setSilent(true)
            .setVisibility(NotificationCompat.VISIBILITY_PUBLIC)
            .setCategory(NotificationCompat.CATEGORY_SERVICE)
            .setPriority(NotificationCompat.PRIORITY_LOW)
            .build()
    }

    private fun badgeColorFor(kind: LiveAgentKind): Int = when (kind) {
        LiveAgentKind.PERMISSION, LiveAgentKind.QUESTION -> Color.rgb(229, 155, 58)
        LiveAgentKind.RUNNING -> Color.rgb(91, 166, 232)
    }

    private fun sessionPendingIntent(
        context: Context,
        requestCode: Int,
        sessionId: String,
        computerId: String,
    ): PendingIntent {
        val intent = Intent(context, MainActivity::class.java)
            .setAction(MainActivity.ACTION_OPEN_SESSION)
            .putExtra(MainActivity.EXTRA_SESSION_ID, sessionId)
            .apply {
                if (computerId.isNotBlank()) {
                    putExtra(MainActivity.EXTRA_COMPUTER_ID, computerId)
                }
            }
            .addFlags(Intent.FLAG_ACTIVITY_CLEAR_TOP or Intent.FLAG_ACTIVITY_SINGLE_TOP)
        return PendingIntent.getActivity(
            context,
            requestCode,
            intent,
            PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE,
        )
    }

    internal fun permissionActionPendingIntent(
        context: Context,
        requestCode: Int,
        computerId: String,
        sessionId: String,
        permissionId: String,
        decision: String,
        alertNotificationId: Int = 0,
    ): PendingIntent {
        val intent = Intent(context, LumeNotificationActionReceiver::class.java)
            .setAction(LumeNotificationActionReceiver.ACTION_RESOLVE_PERMISSION)
            .putExtra(LumeNotificationActionReceiver.EXTRA_COMPUTER_ID, computerId)
            .putExtra(LumeNotificationActionReceiver.EXTRA_SESSION_ID, sessionId)
            .putExtra(LumeNotificationActionReceiver.EXTRA_PERMISSION_ID, permissionId)
            .putExtra(LumeNotificationActionReceiver.EXTRA_DECISION, decision)
            .apply {
                if (alertNotificationId > 0) {
                    putExtra(LumeNotificationActionReceiver.EXTRA_ALERT_NOTIFICATION_ID, alertNotificationId)
                }
            }
        return PendingIntent.getBroadcast(
            context,
            requestCode,
            intent,
            PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE,
        )
    }
}
