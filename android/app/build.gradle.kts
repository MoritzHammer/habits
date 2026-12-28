plugins {
    id("com.android.application")
    id("org.jetbrains.kotlin.android")
}

// Versionsname kommt aus der CI (-PversionName=0.17.0), lokal gilt der Standard.
val versionNameProp = (findProperty("versionName") as String?) ?: "0.1.0"
val versionCodeProp = (findProperty("versionCode") as String?)?.toIntOrNull() ?: 1

android {
    namespace = "org.moritzhammer.habits"
    compileSdk = 35

    defaultConfig {
        applicationId = "org.moritzhammer.habits"
        minSdk = 29
        targetSdk = 35
        versionCode = versionCodeProp
        versionName = versionNameProp
    }

    signingConfigs {
        // Stabiler Schlüssel, damit Updates über die alte Installation gehen.
        // Eigener Schlüssel: Secrets ANDROID_KEYSTORE_BASE64, ANDROID_KEYSTORE_PASSWORD, ANDROID_KEY_ALIAS (siehe android/README.md).
        create("release") {
            val ks = System.getenv("ANDROID_KEYSTORE_FILE")
            if (ks != null && file(ks).exists()) {
                storeFile = file(ks)
                storePassword = System.getenv("ANDROID_KEYSTORE_PASSWORD")
                keyAlias = System.getenv("ANDROID_KEY_ALIAS")
                keyPassword = System.getenv("ANDROID_KEYSTORE_PASSWORD")
            } else {
                storeFile = file("../habits-sideload.keystore")
                storePassword = "habits-sideload"
                keyAlias = "habits"
                keyPassword = "habits-sideload"
            }
        }
    }

    buildTypes {
        release {
            isMinifyEnabled = false
            signingConfig = signingConfigs.getByName("release")
        }
    }

    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }
    kotlinOptions {
        jvmTarget = "17"
    }
    lint {
        abortOnError = false
    }
}
