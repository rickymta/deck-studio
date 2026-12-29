plugins {
    alias(libs.plugins.android.application)
    alias(libs.plugins.kotlin.serialization)
}

android {
    namespace = "io.github.rickymta.deckstudio"
    compileSdk = 36

    defaultConfig {
        applicationId = "io.github.rickymta.deckstudio"
        minSdk = 21
        targetSdk = 36
        // versionCode = major * 10000 + minor * 100 + patch (0.0.1 -> 1). `pnpm release` keeps it in sync.
        versionCode = 10
        versionName = "0.0.10"
    }

    // Release signing comes from the environment only (CI decodes the keystore secret into a temp
    // file); nothing secret lives in the repo and local builds are unaffected when the variables are unset.
    val releaseKeystore = System.getenv("DECKSTUDIO_KEYSTORE_FILE")
    val releaseSigning =
        if (!releaseKeystore.isNullOrBlank() && file(releaseKeystore).isFile) {
            signingConfigs.create("release") {
                storeFile = file(releaseKeystore)
                storePassword = System.getenv("DECKSTUDIO_KEYSTORE_PASSWORD")
                keyAlias = System.getenv("DECKSTUDIO_KEY_ALIAS")
                keyPassword = System.getenv("DECKSTUDIO_KEY_PASSWORD")
            }
        } else {
            null
        }

    buildTypes {
        debug {
            // -Pdeckstudio.idSuffix=.test installs a test build next to the real app.
            applicationIdSuffix = providers.gradleProperty("deckstudio.idSuffix").orNull
        }
        release {
            if (releaseSigning != null) signingConfig = releaseSigning
        }
    }

    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }

    buildFeatures {
        buildConfig = true
    }

    sourceSets["test"].resources.srcDir("../../protocol/fixtures")
}

kotlin {
    compilerOptions {
        jvmTarget.set(org.jetbrains.kotlin.gradle.dsl.JvmTarget.JVM_17)
    }
}

dependencies {
    implementation(libs.okhttp)
    implementation(libs.kotlinx.serialization.json)
    implementation(libs.zxing.core)

    testImplementation(libs.junit)
    testImplementation(libs.okhttp.mockwebserver)
}
