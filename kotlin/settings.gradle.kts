pluginManagement {
    repositories {
        gradlePluginPortal()
        mavenCentral()
    }
}

dependencyResolutionManagement {
    repositoriesMode = RepositoriesMode.FAIL_ON_PROJECT_REPOS
    repositories { mavenCentral() }
}

rootProject.name = "nu9ve-kotlin"

// One line per piece. What they share is in build.gradle.kts.
include(":nu9ve-json")
include(":nu9ve-items")
include(":nu9ve-transcript")
include(":nu9ve-sealed")
include(":nu9ve-words")
include(":nu9ve-draw-list")

// The pieces that paint on Android compile against its jar, so they are only here when this machine has its SDK. The
// oldest platform from Android 12 on: what compiles against it is in every phone the pieces are for.
val androidJar =
    listOfNotNull(
        System.getenv("ANDROID_HOME"),
        System.getenv("ANDROID_SDK_ROOT"),
        System.getProperty("user.home") + "/Library/Android/sdk",
        System.getProperty("user.home") + "/Android/Sdk",
        System.getenv("LOCALAPPDATA")?.let { "$it/Android/Sdk" },
    ).flatMap { File(it, "platforms").listFiles().orEmpty().toList() }
        .mapNotNull { folder -> Regex("android-(\\d+).*").matchEntire(folder.name)?.let { it.groupValues[1].toInt() to folder } }
        .filter { (version, folder) -> version >= 31 && folder.resolve("android.jar").isFile }
        .minByOrNull { (version, _) -> version }
        ?.second?.resolve("android.jar")
if (androidJar != null) {
    include(":nu9ve-draw-list-canvas")
    (gradle as ExtensionAware).extra["nu9ve.androidJar"] = androidJar
}
