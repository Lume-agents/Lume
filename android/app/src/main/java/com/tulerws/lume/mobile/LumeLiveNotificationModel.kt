package com.tulerws.lume.mobile

import org.json.JSONObject

internal enum class LiveAgentKind {
    PERMISSION,
    QUESTION,
    RUNNING,
}

internal data class LiveAgentItem(
    val id: String,
    val seed: String,
    val name: String,
    val subtitle: String,
    val kind: LiveAgentKind,
    val badgeText: String,
)

internal data class LiveNotificationModel(
    val headline: String,
    val summary: String,
    val connectionBadge: String,
    val isOnline: Boolean,
    val hasRunning: Boolean,
    val hasAttention: Boolean,
    val agents: List<LiveAgentItem>,
    val totalActive: Int,
) {
    val fingerprint: String = buildString {
        append(headline).append('|')
        append(summary).append('|')
        append(connectionBadge).append('|')
        append(isOnline).append('|')
        append(totalActive)
        for (agent in agents.take(4)) {
            append('|').append(agent.id).append(':').append(agent.name)
                .append(':').append(agent.subtitle).append(':').append(agent.kind.name)
        }
    }
}

internal data class LiveSessionInput(
    val id: String,
    val status: String,
    val hasPendingPermission: Boolean,
    val hasPendingQuestion: Boolean,
    val sessionName: String = "",
    val nativeSessionId: String = "",
    val project: String = "",
    val workingDirectory: String = "",
    val agentLabel: String = "",
)

internal object LumeLiveNotificationParser {
    fun build(
        snapshot: JSONObject?,
        connectionDetail: String,
        connectionBadge: String,
        isOnline: Boolean,
        language: String,
    ): LiveNotificationModel {
        val parsed = mutableListOf<LiveSessionInput>()
        val sessions = snapshot?.optJSONArray("sessions")
        if (sessions != null) {
            for (index in 0 until sessions.length()) {
                val session = sessions.optJSONObject(index) ?: continue
                parsed.add(
                    LiveSessionInput(
                        id = session.optString("id"),
                        status = session.optString("status"),
                        hasPendingPermission = session.optJSONObject("pendingPermission") != null,
                        hasPendingQuestion = session.optJSONObject("pendingQuestion") != null,
                        sessionName = session.optString("sessionName"),
                        nativeSessionId = session.optString("nativeSessionId"),
                        project = session.optString("project"),
                        workingDirectory = session.optString("workingDirectory"),
                        agentLabel = session.optString("agentLabel"),
                    ),
                )
            }
        }
        return buildFromSessions(parsed, connectionDetail, connectionBadge, isOnline, language)
    }

    fun buildFromSessions(
        sessions: List<LiveSessionInput>,
        connectionDetail: String,
        connectionBadge: String,
        isOnline: Boolean,
        language: String,
    ): LiveNotificationModel {
        val pt = language.lowercase().startsWith("pt")
        val items = mutableListOf<LiveAgentItem>()
        for (session in sessions) {
            val id = session.id.trim()
            if (id.isEmpty()) continue
            val status = session.status.trim()
            val hasPermission = status == "permission_required" || session.hasPendingPermission
            val hasQuestion = session.hasPendingQuestion
            val kind = when {
                hasPermission -> LiveAgentKind.PERMISSION
                hasQuestion -> LiveAgentKind.QUESTION
                status == "running" -> LiveAgentKind.RUNNING
                else -> continue
            }
            val name = displayName(session.sessionName, session.project, session.agentLabel)
            val seed = avatarSeed(session.nativeSessionId, session.sessionName, id)
            val subtitle = subtitle(session.agentLabel, session.workingDirectory, session.project)
            val badgeText = when (kind) {
                LiveAgentKind.PERMISSION -> if (pt) "Permissão" else "Approve"
                LiveAgentKind.QUESTION -> if (pt) "Pergunta" else "Question"
                LiveAgentKind.RUNNING -> if (pt) "Rodando" else "Running"
            }
            items.add(
                LiveAgentItem(
                    id = id,
                    seed = seed,
                    name = name,
                    subtitle = subtitle,
                    kind = kind,
                    badgeText = badgeText,
                ),
            )
        }

        // Prioritize agents waiting for human action (permission/question), then running agents.
        val sorted = items.sortedWith(compareBy<LiveAgentItem> {
            when (it.kind) {
                LiveAgentKind.PERMISSION -> 0
                LiveAgentKind.QUESTION -> 1
                LiveAgentKind.RUNNING -> 2
            }
        })

        val attentionCount = sorted.count { it.kind != LiveAgentKind.RUNNING }
        val runningCount = sorted.count { it.kind == LiveAgentKind.RUNNING }
        val total = sorted.size

        val headline = when {
            !isOnline && total == 0 -> connectionDetail.ifBlank {
                if (pt) "Reconectando ao Lume…" else "Reconnecting to Lume…"
            }
            attentionCount > 0 && runningCount > 0 -> if (pt) {
                "$attentionCount precisa de você · $runningCount rodando"
            } else {
                "$attentionCount waiting · $runningCount running"
            }
            attentionCount > 0 -> if (pt) {
                if (attentionCount == 1) "1 agente esperando você" else "$attentionCount agentes esperando você"
            } else {
                if (attentionCount == 1) "1 agent waiting for you" else "$attentionCount agents waiting for you"
            }
            runningCount > 0 -> if (pt) {
                if (runningCount == 1) "1 agente rodando" else "$runningCount agentes rodando"
            } else {
                if (runningCount == 1) "1 agent running" else "$runningCount agents running"
            }
            else -> if (pt) "Monitorando seus agentes" else "Monitoring your agents"
        }

        val summary = when {
            total > 0 -> {
                val names = sorted.take(2).joinToString(" · ") { it.name }
                if (total > 2) "$names +${total - 2}" else names
            }
            !isOnline -> connectionDetail.ifBlank {
                if (pt) "Aguardando conexão segura…" else "Waiting for secure connection…"
            }
            else -> if (pt) {
                "Nenhum agente rodando · $connectionBadge"
            } else {
                "No agents running · $connectionBadge"
            }
        }

        return LiveNotificationModel(
            headline = headline,
            summary = summary,
            connectionBadge = connectionBadge,
            isOnline = isOnline,
            hasRunning = runningCount > 0,
            hasAttention = attentionCount > 0,
            agents = sorted,
            totalActive = total,
        )
    }

    fun displayName(sessionName: String, project: String, agentLabel: String): String {
        val custom = sessionName.trim()
        if (custom.isNotEmpty()) return custom
        val proj = project.trim()
        if (proj.isNotEmpty()) return proj
        val label = agentLabel.trim()
        return label.ifEmpty { "AI" }
    }

    fun avatarSeed(nativeSessionId: String, sessionName: String, fallbackId: String): String {
        val nativeId = nativeSessionId.trim()
        if (nativeId.isNotEmpty()) return nativeId
        val name = sessionName.trim()
        if (name.isNotEmpty()) return name
        return fallbackId
    }

    fun subtitle(agentLabel: String, workingDirectory: String, projectName: String): String {
        val agent = agentLabel.trim()
        val workingDir = workingDirectory.trim().trimEnd('/', '\\')
        val folder = workingDir.substringAfterLast('/').substringAfterLast('\\').trim()
        val project = folder.ifEmpty { projectName.trim() }
        return when {
            agent.isNotEmpty() && project.isNotEmpty() && !agent.equals(project, ignoreCase = true) -> "$agent · $project"
            agent.isNotEmpty() -> agent
            project.isNotEmpty() -> project
            else -> "Lume"
        }
    }

    fun sessionDisplayName(session: JSONObject): String =
        displayName(session.optString("sessionName"), session.optString("project"), session.optString("agentLabel"))

    fun sessionAvatarSeed(session: JSONObject, fallbackId: String): String =
        avatarSeed(session.optString("nativeSessionId"), session.optString("sessionName"), fallbackId)

    fun sessionSubtitle(session: JSONObject): String =
        subtitle(session.optString("agentLabel"), session.optString("workingDirectory"), session.optString("project"))
}
