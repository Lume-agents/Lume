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
    val computerId: String = "",
    val computerName: String = "",
    val permissionId: String = "",
    val permissionSummary: String = "",
    val canQuickApprove: Boolean = false,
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
            append('|').append(agent.computerId).append(':').append(agent.id).append(':').append(agent.name)
                .append(':').append(agent.subtitle).append(':').append(agent.kind.name)
                .append(':').append(agent.permissionId).append(':').append(agent.canQuickApprove)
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
    val computerId: String = "",
    val computerName: String = "",
    val permissionId: String = "",
    val permissionSummary: String = "",
    val canApprove: Boolean = true,
)

internal data class LiveComputerSnapshotInput(
    val computerId: String,
    val computerName: String,
    val snapshot: JSONObject?,
    val isOnline: Boolean,
    val transportBadge: String,
)

internal object LumeLiveNotificationParser {
    fun build(
        snapshot: JSONObject?,
        connectionDetail: String,
        connectionBadge: String,
        isOnline: Boolean,
        language: String,
        computerId: String = "",
        computerName: String = "",
        quickActionsEnabled: Boolean = true,
    ): LiveNotificationModel {
        val parsed = extractSessions(snapshot, computerId, computerName, language)
        return buildFromSessions(
            sessions = parsed,
            connectionDetail = connectionDetail,
            connectionBadge = connectionBadge,
            isOnline = isOnline,
            language = language,
            showComputerName = false,
            quickActionsEnabled = quickActionsEnabled,
        )
    }

    fun buildMulti(
        computers: List<LiveComputerSnapshotInput>,
        connectionDetail: String,
        language: String,
        quickActionsEnabled: Boolean = true,
    ): LiveNotificationModel {
        val pt = language.lowercase().startsWith("pt")
        if (computers.isEmpty()) {
            return buildFromSessions(
                sessions = emptyList(),
                connectionDetail = connectionDetail,
                connectionBadge = "Lume",
                isOnline = false,
                language = language,
                showComputerName = false,
                quickActionsEnabled = quickActionsEnabled,
            )
        }
        val multi = computers.size > 1
        val onlineCount = computers.count { it.isOnline }
        val anyOnline = onlineCount > 0
        val badge = when {
            !multi -> {
                val single = computers.first()
                if (single.isOnline) single.transportBadge else if (pt) "Reconectando" else "Reconnecting"
            }
            onlineCount == computers.size -> "$onlineCount PCs"
            onlineCount > 0 -> "$onlineCount/${computers.size} PCs"
            else -> if (pt) "Reconectando" else "Reconnecting"
        }
        val combined = mutableListOf<LiveSessionInput>()
        for (computer in computers) {
            if (!computer.isOnline && computer.snapshot == null) continue
            combined.addAll(
                extractSessions(
                    snapshot = if (computer.isOnline) computer.snapshot else null,
                    computerId = computer.computerId,
                    computerName = computer.computerName,
                    language = language,
                ),
            )
        }
        return buildFromSessions(
            sessions = combined,
            connectionDetail = connectionDetail,
            connectionBadge = badge,
            isOnline = anyOnline,
            language = language,
            showComputerName = multi,
            quickActionsEnabled = quickActionsEnabled,
        )
    }

    fun extractSessions(
        snapshot: JSONObject?,
        computerId: String,
        computerName: String,
        language: String,
    ): List<LiveSessionInput> {
        val parsed = mutableListOf<LiveSessionInput>()
        val sessions = snapshot?.optJSONArray("sessions") ?: return parsed
        for (index in 0 until sessions.length()) {
            val session = sessions.optJSONObject(index) ?: continue
            val pendingPermission = session.optJSONObject("pendingPermission")
            val capabilities = session.optJSONObject("capabilities")
            val canApprove = capabilities == null || capabilities.optBoolean("canApprove", true)
            parsed.add(
                LiveSessionInput(
                    id = session.optString("id"),
                    status = session.optString("status"),
                    hasPendingPermission = pendingPermission != null,
                    hasPendingQuestion = session.optJSONObject("pendingQuestion") != null,
                    sessionName = session.optString("sessionName"),
                    nativeSessionId = session.optString("nativeSessionId"),
                    project = session.optString("project"),
                    workingDirectory = session.optString("workingDirectory"),
                    agentLabel = session.optString("agentLabel"),
                    computerId = computerId,
                    computerName = computerName,
                    permissionId = pendingPermission?.optString("id").orEmpty(),
                    permissionSummary = permissionDetail(pendingPermission, language),
                    canApprove = canApprove,
                ),
            )
        }
        return parsed
    }

    fun buildFromSessions(
        sessions: List<LiveSessionInput>,
        connectionDetail: String,
        connectionBadge: String,
        isOnline: Boolean,
        language: String,
        showComputerName: Boolean = false,
        quickActionsEnabled: Boolean = true,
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
            val baseSubtitle = subtitle(session.agentLabel, session.workingDirectory, session.project)
            val pcName = session.computerName.trim()
            val formattedSubtitle = if (showComputerName && pcName.isNotEmpty()) {
                "$pcName · $baseSubtitle"
            } else {
                baseSubtitle
            }
            val badgeText = when (kind) {
                LiveAgentKind.PERMISSION -> if (pt) "Permissão" else "Approve"
                LiveAgentKind.QUESTION -> if (pt) "Pergunta" else "Question"
                LiveAgentKind.RUNNING -> if (pt) "Rodando" else "Running"
            }
            val permId = session.permissionId.trim()
            val canQuickApprove = quickActionsEnabled &&
                kind == LiveAgentKind.PERMISSION &&
                session.canApprove &&
                permId.isNotEmpty()
            items.add(
                LiveAgentItem(
                    id = id,
                    seed = seed,
                    name = name,
                    subtitle = formattedSubtitle,
                    kind = kind,
                    badgeText = badgeText,
                    computerId = session.computerId.trim(),
                    computerName = pcName,
                    permissionId = permId,
                    permissionSummary = session.permissionSummary.trim(),
                    canQuickApprove = canQuickApprove,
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

    fun permissionDetail(pendingPermission: JSONObject?, language: String): String {
        if (pendingPermission == null) return ""
        val pt = language.lowercase().startsWith("pt")
        val rawSummary = pendingPermission.opt("summary")
        val summary = when (rawSummary) {
            is JSONObject -> {
                val preferred = if (pt) rawSummary.optString("ptBr").ifBlank { rawSummary.optString("pt-BR") } else rawSummary.optString("en")
                preferred.ifBlank { rawSummary.optString("en") }.ifBlank { rawSummary.optString("ptBr") }.trim()
            }
            is String -> rawSummary.trim()
            else -> ""
        }
        val resource = pendingPermission.optString("resource").trim()
        return when {
            summary.isNotEmpty() && resource.isNotEmpty() && !summary.contains(resource, ignoreCase = true) -> "$summary · $resource"
            summary.isNotEmpty() -> summary
            resource.isNotEmpty() -> resource
            else -> ""
        }.take(96)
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
