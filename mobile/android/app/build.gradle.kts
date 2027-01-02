plugins {
    id("com.android.application")
    id("kotlin-android")
    // The Flutter Gradle Plugin must be applied after the Android and Kotlin Gradle plugins.
    id("dev.flutter.flutter-gradle-plugin")
}

android {
    namespace = "ai.aixlarity.mobile"
    compileSdk = flutter.compileSdkVersion
    ndkVersion = flutter.ndkVersion

    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }

    kotlinOptions {
        jvmTarget = JavaVersion.VERSION_17.toString()
    }

    defaultConfig {
        applicationId = "ai.aixlarity.mobile"
        // You can update the following values to match your application needs.
        // For more information, see: https://flutter.dev/to/review-gradle-config.
        minSdk = flutter.minSdkVersion
        targetSdk = flutter.targetSdkVersion
        versionCode = flutter.versionCode
        versionName = flutter.versionName
    }

    buildTypes {
        debug {
            // The optional loopback APK must coexist with the Play build.
            val local = System.getenv("AIXLARITY_LOCAL_PREVIEW") == "1"
            if (local) applicationIdSuffix = ".localpreview"
            manifestPlaceholders["debugLabel"] = if (local) "Aixlarity Local" else "Aixlarity"
        }
        release {
            // An installable internal preview is opt-in. Never sign production
            // bundles with the development key by default.
            if (System.getenv("AIXLARITY_PREVIEW_APK") == "1") {
                signingConfig = signingConfigs.getByName("debug")
            }
        }
    }
}

flutter {
    source = "../.."
}
