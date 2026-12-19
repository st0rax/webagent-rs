package com.example.webagent_android_poc

import android.os.Bundle

/**
 * Thin Activity shell. WryActivity creates and owns the native WebView; the
 * Rust side supplies the window/webview through tao's JNI callbacks.
 */
class MainActivity : WryActivity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
    }
}