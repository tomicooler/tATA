package com.tomicooler.tata.app

import android.app.Application
import com.tomicooler.tata.app.data.NotificationHelper
import org.maplibre.android.MapLibre

class TataApplication : Application() {
    lateinit var container: AppContainer
        private set

    override fun onCreate() {
        super.onCreate()
        MapLibre.getInstance(this)
        NotificationHelper.ensureChannel(this)
        container = AppContainer(this)
    }
}
