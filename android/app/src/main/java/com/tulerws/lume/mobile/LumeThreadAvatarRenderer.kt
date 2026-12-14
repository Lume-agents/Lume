package com.tulerws.lume.mobile

import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.Color
import android.graphics.Paint
import android.graphics.Path
import android.graphics.RectF
import android.util.LruCache

internal enum class ThreadAvatarBody {
    CUBE, CAPSULE, GEM, ARCH, SPHERE, STACK, TRIANGLE, PENTAGON
}

internal data class ThreadAvatarPalette(
    val background: Int,
    val base: Int,
    val light: Int,
    val shade: Int,
    val deep: Int,
)

internal data class ThreadAvatarEye(
    val cx: Float,
    val cy: Float,
    val rx: Float,
    val ry: Float,
    val rotate: Float,
)

internal data class ThreadAvatarConfig(
    val body: ThreadAvatarBody,
    val palette: ThreadAvatarPalette,
    val offsetX: Float,
    val offsetY: Float,
    val tilt: Float,
    val eyes: Pair<ThreadAvatarEye, ThreadAvatarEye>,
)

internal object LumeThreadAvatar {
    private val palettes = listOf(
        ThreadAvatarPalette(0xFFDCEFE5.toInt(), 0xFF61B789.toInt(), 0xFF9BD6B4.toInt(), 0xFF398267.toInt(), 0xFF245C4A.toInt()),
        ThreadAvatarPalette(0xFFDCEBF2.toInt(), 0xFF5BA6CF.toInt(), 0xFFA2D2E8.toInt(), 0xFF3A739E.toInt(), 0xFF28536F.toInt()),
        ThreadAvatarPalette(0xFFF2E4D1.toInt(), 0xFFDF9462.toInt(), 0xFFF2C299.toInt(), 0xFFA65F42.toInt(), 0xFF704231.toInt()),
        ThreadAvatarPalette(0xFFEBE1F2.toInt(), 0xFF9876C6.toInt(), 0xFFC8B1E4.toInt(), 0xFF675193.toInt(), 0xFF473968.toInt()),
        ThreadAvatarPalette(0xFFEFE8C9.toInt(), 0xFFC8AA45.toInt(), 0xFFE5D68A.toInt(), 0xFF8F7731.toInt(), 0xFF655425.toInt()),
        ThreadAvatarPalette(0xFFF0DFE2.toInt(), 0xFFCF7787.toInt(), 0xFFE7AEB8.toInt(), 0xFF985263.toInt(), 0xFF693A48.toInt()),
    )

    private val extraPalettes = listOf(
        ThreadAvatarPalette(0xFFD6EFEE.toInt(), 0xFF3FB5AD.toInt(), 0xFF8FD9D2.toInt(), 0xFF2A807F.toInt(), 0xFF1B5757.toInt()),
        ThreadAvatarPalette(0xFFF5DFDB.toInt(), 0xFFE06A5A.toInt(), 0xFFF3A99B.toInt(), 0xFFA3453A.toInt(), 0xFF6E2E27.toInt()),
        ThreadAvatarPalette(0xFFE6EFCF.toInt(), 0xFF8FB83E.toInt(), 0xFFC1DC82.toInt(), 0xFF628A24.toInt(), 0xFF425E19.toInt()),
        ThreadAvatarPalette(0xFFDFE3F5.toInt(), 0xFF6577D4.toInt(), 0xFFA6B2EC.toInt(), 0xFF4453A1.toInt(), 0xFF2E386F.toInt()),
        ThreadAvatarPalette(0xFFF3DCEE.toInt(), 0xFFC765B5.toInt(), 0xFFE5A5D9.toInt(), 0xFF8E4283.toInt(), 0xFF612C59.toInt()),
        ThreadAvatarPalette(0xFFEAE0D5.toInt(), 0xFFA98467.toInt(), 0xFFD2B79E.toInt(), 0xFF76563F.toInt(), 0xFF503A2B.toInt()),
    )

    private val baseBodies = listOf(
        ThreadAvatarBody.CUBE,
        ThreadAvatarBody.CAPSULE,
        ThreadAvatarBody.GEM,
        ThreadAvatarBody.ARCH,
        ThreadAvatarBody.SPHERE,
        ThreadAvatarBody.STACK,
    )

    private val expressions = listOf(
        ThreadAvatarEye(25f, 33f, 3.2f, 5.1f, -4f) to ThreadAvatarEye(37f, 33f, 3.2f, 5.1f, 4f),
        ThreadAvatarEye(25f, 34f, 3.8f, 2.1f, 5f) to ThreadAvatarEye(38f, 34f, 3.8f, 2.1f, -5f),
        ThreadAvatarEye(25f, 34f, 3.7f, 1.15f, -7f) to ThreadAvatarEye(38f, 33f, 3.1f, 5f, 5f),
        ThreadAvatarEye(25f, 32f, 3.7f, 5.5f, -8f) to ThreadAvatarEye(38f, 34f, 2.8f, 4.2f, 8f),
        ThreadAvatarEye(23.5f, 33f, 3.1f, 4.8f, -3f) to ThreadAvatarEye(35.5f, 33f, 3.1f, 4.8f, 3f),
        ThreadAvatarEye(25f, 33f, 3.1f, 4.8f, 14f) to ThreadAvatarEye(38f, 33f, 3.1f, 4.8f, -14f),
    )

    private val cache = object : LruCache<String, Bitmap>(32) {}

    /** Matches `hashThreadAvatarSeed` in `src/lib/threadAvatar.ts` bit-for-bit. */
    fun hashSeed(value: String): UInt {
        var hash = 2166136261u
        for (index in value.indices) {
            hash = hash xor value[index].code.toUInt()
            hash *= 16777619u
        }
        return hash
    }

    /** Matches `createThreadAvatarConfig` in `src/lib/threadAvatar.ts`. */
    fun configFor(seed: String): ThreadAvatarConfig {
        val hash = hashSeed(seed.ifEmpty { "lume-thread" })
        val palette = if (((hash shr 24) % 3u) == 0u) {
            extraPalettes[((hash shr 26) % extraPalettes.size.toUInt()).toInt()]
        } else {
            palettes[(hash % palettes.size.toUInt()).toInt()]
        }
        val shapeSlot = ((hash shr 20) % 12u).toInt()
        val body = when (shapeSlot) {
            0 -> ThreadAvatarBody.TRIANGLE
            1 -> ThreadAvatarBody.PENTAGON
            else -> baseBodies[((hash shr 4) % baseBodies.size.toUInt()).toInt()]
        }
        return ThreadAvatarConfig(
            body = body,
            palette = palette,
            offsetX = (((hash shr 8) % 7u).toInt() - 3).toFloat(),
            offsetY = (((hash shr 11) % 5u).toInt() - 2).toFloat(),
            tilt = (((hash shr 14) % 9u).toInt() - 4).toFloat(),
            eyes = expressions[((hash shr 18) % expressions.size.toUInt()).toInt()],
        )
    }

    /**
     * Renders a crisp squircle ThreadAvatar Bitmap (optionally with a corner live status dot
     * matching running/attention/completed/failed states).
     */
    fun renderBitmap(
        seed: String,
        sizePx: Int,
        statusBadgeColor: Int? = null,
    ): Bitmap {
        val clamped = sizePx.coerceIn(32, 256)
        val cacheKey = "$seed|$clamped|${statusBadgeColor ?: 0}"
        cache.get(cacheKey)?.takeIf { !it.isRecycled }?.let { return it }

        val config = configFor(seed)
        val bitmap = Bitmap.createBitmap(clamped, clamped, Bitmap.Config.ARGB_8888)
        val canvas = Canvas(bitmap)
        val scale = clamped / 64f
        val paint = Paint(Paint.ANTI_ALIAS_FLAG).apply { style = Paint.Style.FILL }

        canvas.save()
        canvas.scale(scale, scale)

        // Rounded squircle background card.
        val bgRect = RectF(1f, 1f, 63f, 63f)
        paint.color = config.palette.background
        canvas.drawRoundRect(bgRect, 17f, 17f, paint)

        // Clip interior shapes to the squircle.
        val clipPath = Path().apply { addRoundRect(bgRect, 17f, 17f, Path.Direction.CW) }
        canvas.save()
        canvas.clipPath(clipPath)

        // Soft ground shadow.
        paint.color = withAlpha(config.palette.deep, 38)
        canvas.drawOval(RectF(14f, 46f, 50f, 56f), paint)

        // Character body + eyes.
        canvas.save()
        canvas.translate(config.offsetX, config.offsetY)
        canvas.rotate(config.tilt, 32f, 33f)

        drawBody(canvas, paint, config)
        drawEye(canvas, paint, config.eyes.first)
        drawEye(canvas, paint, config.eyes.second)

        canvas.restore()
        canvas.restore()

        // Optional live status indicator dot at bottom-right with clean halo cutout.
        if (statusBadgeColor != null) {
            paint.color = Color.WHITE
            canvas.drawCircle(53.5f, 53.5f, 9.5f, paint)
            paint.color = statusBadgeColor
            canvas.drawCircle(53.5f, 53.5f, 6.8f, paint)
        }

        canvas.restore()
        cache.put(cacheKey, bitmap)
        return bitmap
    }

    private fun drawBody(canvas: Canvas, paint: Paint, config: ThreadAvatarConfig) {
        val p = config.palette
        when (config.body) {
            ThreadAvatarBody.CUBE -> {
                paint.color = p.light
                canvas.drawPath(polygon(16f, 23f, 23f, 16f, 50f, 16f, 43f, 23f), paint)
                paint.color = p.shade
                canvas.drawPath(polygon(43f, 23f, 50f, 16f, 50f, 43f, 43f, 50f), paint)
                paint.color = p.base
                canvas.drawRoundRect(RectF(14f, 23f, 43f, 50f), 7f, 7f, paint)
            }
            ThreadAvatarBody.CAPSULE -> {
                paint.color = p.shade
                canvas.drawRoundRect(RectF(20f, 18f, 53f, 49f), 11f, 11f, paint)
                paint.color = p.base
                canvas.drawRoundRect(RectF(12f, 18f, 46f, 49f), 16f, 16f, paint)
                paint.color = withAlpha(p.light, 204)
                canvas.drawOval(RectF(17f, 19f, 41f, 27f), paint)
            }
            ThreadAvatarBody.GEM -> {
                paint.color = p.base
                canvas.drawPath(polygon(32f, 14f, 50f, 24f, 46f, 46f, 32f, 53f, 15f, 45f, 12f, 24f), paint)
                paint.color = p.light
                canvas.drawPath(polygon(32f, 14f, 50f, 24f, 38f, 29f, 12f, 24f), paint)
                paint.color = p.shade
                canvas.drawPath(polygon(38f, 29f, 50f, 24f, 46f, 46f, 32f, 53f), paint)
            }
            ThreadAvatarBody.ARCH -> {
                paint.color = p.shade
                canvas.drawPath(archPath(16f, 14f, 53f, 48f, 17f), paint)
                paint.color = p.base
                canvas.drawPath(archPath(11f, 15f, 47f, 48f, 16f), paint)
                paint.color = withAlpha(p.light, 209)
                canvas.drawOval(RectF(15f, 17f, 40f, 26f), paint)
            }
            ThreadAvatarBody.SPHERE -> {
                paint.color = p.shade
                canvas.drawCircle(33f, 33f, 19f, paint)
                paint.color = p.base
                canvas.drawCircle(29f, 31f, 18f, paint)
                paint.color = withAlpha(p.light, 224)
                canvas.drawOval(RectF(16f, 16f, 39f, 26f), paint)
            }
            ThreadAvatarBody.TRIANGLE -> {
                paint.color = p.shade
                canvas.drawPath(polygon(34f, 13f, 54f, 43f, 46f, 49f, 11f, 47f), paint)
                paint.color = p.base
                canvas.drawPath(polygon(34f, 13f, 11f, 47f, 46f, 49f), paint)
                paint.color = withAlpha(p.light, 194)
                canvas.drawPath(polygon(34f, 13f, 11f, 47f, 23f, 48f), paint)
                paint.color = p.shade
                canvas.drawPath(polygon(34f, 13f, 46f, 49f, 54f, 43f), paint)
            }
            ThreadAvatarBody.PENTAGON -> {
                paint.color = p.shade
                canvas.drawPath(polygon(36f, 12f, 55f, 23f, 50f, 46f, 43f, 50f, 20f, 50f, 10f, 27f), paint)
                paint.color = p.base
                canvas.drawPath(polygon(32f, 15f, 48f, 25f, 43f, 48f, 20f, 48f, 13f, 25f), paint)
                paint.color = p.light
                canvas.drawPath(polygon(32f, 15f, 39f, 12f, 55f, 23f, 48f, 25f), paint)
                paint.color = p.shade
                canvas.drawPath(polygon(48f, 25f, 55f, 23f, 50f, 46f, 43f, 48f), paint)
            }
            ThreadAvatarBody.STACK -> {
                paint.color = p.shade
                canvas.drawPath(polygon(18f, 17f, 43f, 17f, 50f, 24f, 50f, 47f, 18f, 47f), paint)
                paint.color = p.base
                canvas.drawRoundRect(RectF(11f, 24f, 45f, 49f), 7f, 7f, paint)
                paint.color = p.light
                canvas.drawPath(polygon(18f, 17f, 43f, 17f, 37f, 25f, 11f, 25f), paint)
                paint.color = p.base
                canvas.drawRoundRect(RectF(18f, 14f, 42f, 22f), 4f, 4f, paint)
            }
        }
    }

    private fun drawEye(canvas: Canvas, paint: Paint, eye: ThreadAvatarEye) {
        paint.color = 0xFF101817.toInt()
        canvas.save()
        canvas.rotate(eye.rotate, eye.cx, eye.cy)
        canvas.drawOval(
            RectF(eye.cx - eye.rx, eye.cy - eye.ry, eye.cx + eye.rx, eye.cy + eye.ry),
            paint,
        )
        canvas.restore()
    }

    private fun polygon(vararg coords: Float): Path = Path().apply {
        if (coords.size >= 2) {
            moveTo(coords[0], coords[1])
            var idx = 2
            while (idx + 1 < coords.size) {
                lineTo(coords[idx], coords[idx + 1])
                idx += 2
            }
            close()
        }
    }

    private fun archPath(left: Float, top: Float, right: Float, bottom: Float, radius: Float): Path =
        Path().apply {
            addRoundRect(
                RectF(left, top, right, bottom),
                floatArrayOf(radius, radius, radius, radius, 4f, 4f, 4f, 4f),
                Path.Direction.CW,
            )
        }

    private fun withAlpha(color: Int, alpha: Int): Int =
        (color and 0x00FFFFFF) or ((alpha.coerceIn(0, 255)) shl 24)
}
