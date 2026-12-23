description = "Paints a checked draw list on an Android Canvas (contracts/nu9ve-draw-list-v1.md)"

// A plain jar that only compiles against Android's own: the core does not need its Gradle plugin, and an app adds this
// like any other piece. The oldest platform installed, so that nothing newer slips in. See settings.gradle.kts.
dependencies {
    "api"(project(":nu9ve-draw-list"))
    "compileOnly"(files((gradle as ExtensionAware).extra["nu9ve.androidJar"]!!))
}

// What only an Android can say: `scripts/check-android.sh` runs it there, without an app. Everything it needs goes in
// one folder, for d8.
val main = the<SourceSetContainer>()["main"]
val device: SourceSet by the<SourceSetContainer>().creating {
    compileClasspath += main.output + main.compileClasspath
    runtimeClasspath += main.output + main.runtimeClasspath
}
dependencies { "deviceImplementation"(project(":nu9ve-json")) }

val deviceJar = tasks.register<Jar>("deviceJar") {
    archiveClassifier = "device"
    from(device.output)
}
tasks.register<Sync>("deviceJars") {
    from(deviceJar, tasks.named("jar"), configurations["deviceRuntimeClasspath"], configurations["runtimeClasspath"])
    into(layout.buildDirectory.dir("device"))
}
