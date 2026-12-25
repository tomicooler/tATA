package com.tomicooler.tata.app.protocol

import com.tomicooler.tata.proto.ConfigUpdate
import com.tomicooler.tata.proto.ProtectorEvent
import com.tomicooler.tata.proto.TataCommand
import com.tomicooler.tata.proto.tataCommand
import java.util.Base64

object TataProtocol {
    const val PREFIX = "\$Tata"
    const val VERSION = 1

    private val urlEncoder = Base64.getUrlEncoder().withoutPadding()
    private val urlDecoder = Base64.getUrlDecoder()

    fun encodeCommand(command: TataCommand): String {
        val encoded = urlEncoder.encodeToString(command.toByteArray())
        return "$PREFIX/$encoded"
    }

    fun encodeEvent(event: ProtectorEvent): String {
        val encoded = urlEncoder.encodeToString(event.toByteArray())
        return "$PREFIX/$encoded"
    }

    fun decodeEvent(smsBody: String): ProtectorEvent? {
        val trimmed = smsBody.trim()
        val prefixWithSlash = "$PREFIX/"
        if (!trimmed.startsWith(prefixWithSlash)) return null
        val payloadB64 = trimmed.removePrefix(prefixWithSlash)
        if (payloadB64.isEmpty() || payloadB64.contains('/')) return null

        return try {
            val bytes = urlDecoder.decode(payloadB64)
            val event = ProtectorEvent.parseFrom(bytes)
            if (event.version != VERSION) null else event
        } catch (_: Exception) {
            null
        }
    }

    fun decodeCommand(smsBody: String): TataCommand? {
        val trimmed = smsBody.trim()
        val prefixWithSlash = "$PREFIX/"
        if (!trimmed.startsWith(prefixWithSlash)) return null
        val payloadB64 = trimmed.removePrefix(prefixWithSlash)
        if (payloadB64.isEmpty() || payloadB64.contains('/')) return null

        return try {
            val bytes = urlDecoder.decode(payloadB64)
            val cmd = TataCommand.parseFrom(bytes)
            if (cmd.version != VERSION) null else cmd
        } catch (_: Exception) {
            null
        }
    }

    fun refreshCommand(password: String): TataCommand = tataCommand {
        version = VERSION
        this.password = password
        refresh = true
    }

    fun callCommand(password: String): TataCommand = tataCommand {
        version = VERSION
        this.password = password
        call = true
    }

    fun setParkCommand(password: String, enabled: Boolean): TataCommand = tataCommand {
        version = VERSION
        this.password = password
        setPark = enabled
    }

    fun setServiceCommand(password: String, enabled: Boolean): TataCommand = tataCommand {
        version = VERSION
        this.password = password
        setService = enabled
    }

    fun getConfigCommand(password: String): TataCommand = tataCommand {
        version = VERSION
        this.password = password
        getConfig = true
    }

    fun setConfigCommand(password: String, update: ConfigUpdate): TataCommand = tataCommand {
        version = VERSION
        this.password = password
        setConfig = update
    }
}
