plugins { id("com.android.application") }

val apk = providers.environmentVariable("FUSUMA_EDITOR_APK")
val apkHash = providers.environmentVariable("FUSUMA_EDITOR_APK_SHA256")
val taps = providers.environmentVariable("FUSUMA_EDITOR_TAPS")
val generatedAssets = layout.buildDirectory.dir("generated/fusuma-assets")
val stageTargetApk by tasks.registering(Copy::class) {
    val source = apk.orNull ?: error("FUSUMA_EDITOR_APK must name the exact bridge APK")
    from(source) { rename { "fusuma-editor.apk" } }
    into(generatedAssets)
}

android {
    namespace = "org.fusuma.integration"
    compileSdk = 35
    defaultConfig {
        applicationId = "org.fusuma.integration"
        minSdk = 26
        targetSdk = 28 // Test-only harness; permits shell access to its external files on the disposable device.
        testInstrumentationRunner = "androidx.test.runner.AndroidJUnitRunner"
        testInstrumentationRunnerArguments["apkSha256"] = apkHash.orNull ?: error("FUSUMA_EDITOR_APK_SHA256 is required")
        testInstrumentationRunnerArguments["taps"] = taps.orNull ?: error("FUSUMA_EDITOR_TAPS is required")
    }
    sourceSets["main"].assets.srcDir(generatedAssets)
    testOptions {
        animationsDisabled = true
        managedDevices.localDevices.create("phoneApi35") {
            device = "Pixel 6"
            apiLevel = 35
            systemImageSource = "aosp-atd"
            require64Bit = true
            testedAbi = "x86_64"
        }
    }
}
tasks.named("preBuild").configure { dependsOn(stageTargetApk) }
dependencies {
    androidTestImplementation("androidx.test:runner:1.6.2")
    androidTestImplementation("androidx.test.ext:junit:1.2.1")
}
