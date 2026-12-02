plugins {
    id("com.android.application") version "8.7.3"
    id("org.jetbrains.kotlin.android") version "2.1.0"
    id("org.jetbrains.kotlin.plugin.compose") version "2.1.0"
}

android {
    namespace = "com.zhqli.wikit"
    compileSdk = 35
    compileOptions { sourceCompatibility = JavaVersion.VERSION_17; targetCompatibility = JavaVersion.VERSION_17 }
    defaultConfig {
        applicationId = "com.zhqli.wikit"
        minSdk = 29
        targetSdk = 35
        versionCode = 20261130
        versionName = "0.6.0-alpha.1"
        testInstrumentationRunner = "androidx.test.runner.AndroidJUnitRunner"
        ndk { abiFilters += (project.findProperty("wikitAbi") as String? ?: "arm64-v8a,x86_64").split(",") }
    }
    buildFeatures { compose = true }
    sourceSets["main"].jniLibs.srcDir("build/rust")
    sourceSets["androidTest"].assets.srcDirs("../fixtures", "../../../crates/wikit-client/tests/fixtures")
}
val prepareNative by tasks.registering(Exec::class) {
    workingDir(rootDir.resolve("../../.."))
    commandLine("bash", "scripts/mobile-rust.sh", "android",
        project.findProperty("wikitAbi") as String? ?: "arm64-v8a,x86_64")
}

dependencies {
    implementation(files("../vendor/zebkit-0.7.1-android/zebkit.aar").builtBy(prepareNative))
    implementation("androidx.activity:activity-compose:1.10.1")
    implementation("androidx.compose.material3:material3:1.3.2")
    implementation("androidx.lifecycle:lifecycle-viewmodel-compose:2.8.7")
    androidTestImplementation("androidx.test.ext:junit:1.2.1")
    androidTestImplementation("androidx.test:runner:1.6.2")
    androidTestImplementation("androidx.compose.ui:ui-test-junit4:1.7.8")
    debugImplementation("androidx.compose.ui:ui-test-manifest:1.7.8")
}

tasks.named("preBuild") { dependsOn(prepareNative) }
