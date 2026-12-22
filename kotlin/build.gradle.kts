import org.jetbrains.kotlin.gradle.dsl.JvmTarget
import org.jetbrains.kotlin.gradle.dsl.KotlinJvmProjectExtension

plugins {
    alias(libs.plugins.kotlin.jvm) apply false
}

val junit = libs.junit
val examples = layout.projectDirectory.dir("../data").asFile

// In an app's pinned copy (it carries SOURCE next to this folder) the outputs go to the app's own build folder:
// a file left inside the copy would make `sync-core.sh --check` fail.
val pin = rootDir.parentFile
val outputs = if (pin.resolve("SOURCE").isFile) pin.parentFile.parentFile.resolve("build/nu9ve-kotlin") else null
if (outputs != null) layout.buildDirectory = outputs.resolve("root")

// What every piece shares: its own build file only says what it depends on.
subprojects {
    // An app asks for "nu9ve.core:<piece>" and includeBuild gives it this project.
    group = "nu9ve.core"
    version = "1"
    if (outputs != null) layout.buildDirectory = outputs.resolve(name)

    apply(plugin = "org.jetbrains.kotlin.jvm")

    extensions.configure<JavaPluginExtension>("java") {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }
    extensions.configure<KotlinJvmProjectExtension>("kotlin") {
        compilerOptions {
            jvmTarget = JvmTarget.JVM_17
            // Only the API of Java 17, whatever JDK compiles.
            freeCompilerArgs.add("-Xjdk-release=17")
        }
    }
    dependencies.add("testImplementation", junit)

    tasks.withType<Test>().configureEach {
        // The contracts' examples, the same path in this repo and in a pinned copy that carries data/.
        inputs.dir(examples).withPathSensitivity(PathSensitivity.RELATIVE).withPropertyName("examples")
        systemProperty("nu9ve.data", examples.path)
    }
}
