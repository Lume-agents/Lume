package com.tulerws.lume.mobile

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotEquals
import org.junit.Assert.assertTrue
import org.junit.Test

class LumeLiveNotificationTest {
    @Test
    fun threadAvatarHashAndConfigMatchDesktopTypeScript() {
        assertEquals(2914794823u, LumeThreadAvatar.hashSeed("lume-thread"))
        val defaultAvatar = LumeThreadAvatar.configFor("lume-thread")
        assertEquals(ThreadAvatarBody.CUBE, defaultAvatar.body)
        assertEquals(0xFFDCEBF2.toInt(), defaultAvatar.palette.background)
        assertEquals(0xFF5BA6CF.toInt(), defaultAvatar.palette.base)
        assertEquals(1f, defaultAvatar.offsetX)
        assertEquals(2f, defaultAvatar.offsetY)
        assertEquals(-3f, defaultAvatar.tilt)

        assertEquals(4104692552u, LumeThreadAvatar.hashSeed("codex:thread-1"))
        val codexAvatar = LumeThreadAvatar.configFor("codex:thread-1")
        assertEquals(ThreadAvatarBody.CUBE, codexAvatar.body)
        assertEquals(0xFFF2E4D1.toInt(), codexAvatar.palette.background)
        assertEquals(-3f, codexAvatar.offsetX)

        assertEquals(3032262459u, LumeThreadAvatar.hashSeed("claude-session-42"))
        val claudeAvatar = LumeThreadAvatar.configFor("claude-session-42")
        assertEquals(ThreadAvatarBody.CAPSULE, claudeAvatar.body)
        assertEquals(0xFFDFE3F5.toInt(), claudeAvatar.palette.background)
        assertEquals(0xFF6577D4.toInt(), claudeAvatar.palette.base)
        assertEquals(2f, claudeAvatar.offsetX)
        assertEquals(-1f, claudeAvatar.offsetY)
        assertEquals(3f, claudeAvatar.tilt)
    }

    @Test
    fun prioritizesAttentionAndFiltersIdleAgents() {
        val sessions = listOf(
            LiveSessionInput(
                id = "s-idle",
                status = "completed",
                hasPendingPermission = false,
                hasPendingQuestion = false,
                sessionName = "Done Chat",
                agentLabel = "Codex",
            ),
            LiveSessionInput(
                id = "s-run",
                status = "running",
                hasPendingPermission = false,
                hasPendingQuestion = false,
                sessionName = "Backend API",
                nativeSessionId = "native-run",
                workingDirectory = "/home/user/Lume",
                agentLabel = "Claude Code",
            ),
            LiveSessionInput(
                id = "s-perm",
                status = "permission_required",
                hasPendingPermission = true,
                hasPendingQuestion = false,
                sessionName = "Deploy Fix",
                nativeSessionId = "native-perm",
                workingDirectory = "/home/user/Lume",
                agentLabel = "Codex",
            ),
        )

        val ptModel = LumeLiveNotificationParser.buildFromSessions(
            sessions = sessions,
            connectionDetail = "",
            connectionBadge = "Relay",
            isOnline = true,
            language = "pt-BR",
        )
        assertEquals("1 precisa de você · 1 rodando", ptModel.headline)
        assertEquals("Deploy Fix · Backend API", ptModel.summary)
        assertTrue(ptModel.hasRunning)
        assertTrue(ptModel.hasAttention)
        assertEquals(2, ptModel.totalActive)
        assertEquals("s-perm", ptModel.agents[0].id)
        assertEquals("Permissão", ptModel.agents[0].badgeText)
        assertEquals("native-perm", ptModel.agents[0].seed)
        assertEquals("Codex · Lume", ptModel.agents[0].subtitle)
        assertEquals("s-run", ptModel.agents[1].id)
        assertEquals("Rodando", ptModel.agents[1].badgeText)

        val enModel = LumeLiveNotificationParser.buildFromSessions(
            sessions = sessions.filter { it.id == "s-run" },
            connectionDetail = "",
            connectionBadge = "LAN",
            isOnline = true,
            language = "en-US",
        )
        assertEquals("1 agent running", enModel.headline)
        assertEquals("Backend API", enModel.summary)
        assertTrue(enModel.hasRunning)
        assertFalse(enModel.hasAttention)
    }

    @Test
    fun idleModelAndFingerprintStayStable() {
        val idleA = LumeLiveNotificationParser.buildFromSessions(
            sessions = emptyList(),
            connectionDetail = "",
            connectionBadge = "Relay",
            isOnline = true,
            language = "pt-BR",
        )
        val idleB = LumeLiveNotificationParser.buildFromSessions(
            sessions = listOf(
                LiveSessionInput(
                    id = "done-1",
                    status = "completed",
                    hasPendingPermission = false,
                    hasPendingQuestion = false,
                    sessionName = "Finished",
                ),
            ),
            connectionDetail = "",
            connectionBadge = "Relay",
            isOnline = true,
            language = "pt-BR",
        )
        assertEquals("Monitorando seus agentes", idleA.headline)
        assertEquals("Nenhum agente rodando · Relay", idleA.summary)
        assertEquals(idleA.fingerprint, idleB.fingerprint)

        val active = LumeLiveNotificationParser.buildFromSessions(
            sessions = listOf(
                LiveSessionInput(
                    id = "run-1",
                    status = "running",
                    hasPendingPermission = false,
                    hasPendingQuestion = false,
                    sessionName = "Lume",
                ),
            ),
            connectionDetail = "",
            connectionBadge = "Relay",
            isOnline = true,
            language = "pt-BR",
        )
        assertNotEquals(idleA.fingerprint, active.fingerprint)
    }

    @Test
    fun aggregatesMultiPcAndExposesQuickPermissionActions() {
        val sessions = listOf(
            LiveSessionInput(
                id = "s-work-perm",
                status = "permission_required",
                hasPendingPermission = true,
                hasPendingQuestion = false,
                sessionName = "Deploy API",
                workingDirectory = "/home/user/api",
                agentLabel = "Codex",
                computerId = "desktop:work",
                computerName = "Workstation",
                permissionId = "perm-42",
                permissionSummary = "Run npm test",
                canApprove = true,
            ),
            LiveSessionInput(
                id = "s-home-run",
                status = "running",
                hasPendingPermission = false,
                hasPendingQuestion = false,
                sessionName = "Mobile UI",
                workingDirectory = "/home/user/Lume",
                agentLabel = "Claude Code",
                computerId = "desktop:home",
                computerName = "Home PC",
            ),
        )

        val model = LumeLiveNotificationParser.buildFromSessions(
            sessions = sessions,
            connectionDetail = "",
            connectionBadge = "2 PCs",
            isOnline = true,
            language = "pt-BR",
            showComputerName = true,
            quickActionsEnabled = true,
        )

        assertEquals("2 PCs", model.connectionBadge)
        assertEquals(2, model.totalActive)
        assertEquals("Workstation · Codex · api", model.agents[0].subtitle)
        assertEquals("Home PC · Claude Code · Lume", model.agents[1].subtitle)
        assertEquals("desktop:work", model.agents[0].computerId)
        assertEquals("perm-42", model.agents[0].permissionId)
        assertEquals("Run npm test", model.agents[0].permissionSummary)
        assertTrue(model.agents[0].canQuickApprove)
        assertFalse(model.agents[1].canQuickApprove)

        // Biometric verification disables one-tap quick actions in notifications.
        val biometricLocked = LumeLiveNotificationParser.buildFromSessions(
            sessions = sessions,
            connectionDetail = "",
            connectionBadge = "2 PCs",
            isOnline = true,
            language = "pt-BR",
            showComputerName = true,
            quickActionsEnabled = false,
        )
        assertFalse(biometricLocked.agents[0].canQuickApprove)
    }
}
