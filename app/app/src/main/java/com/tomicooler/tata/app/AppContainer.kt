package com.tomicooler.tata.app

import android.content.Context
import com.tomicooler.tata.app.data.TataPreferences
import com.tomicooler.tata.app.sms.CommandDispatcher
import com.tomicooler.tata.app.sms.SmsSender

class AppContainer(context: Context) {
    val preferences = TataPreferences(context)
    val smsSender = SmsSender(context)
    val commandDispatcher = CommandDispatcher(preferences, smsSender)
}
