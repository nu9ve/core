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
