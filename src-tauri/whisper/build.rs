use std::env;

fn main() {
    for source in ["CMakeLists.txt", "src/shim.cpp", "whisper.cpp"] {
        println!("cargo:rerun-if-changed={source}");
    }
    let mut config = cmake::Config::new(".");
    // What `voice::cpu_supported` checks for on x86_64; ARM ignores them.
    // ggml leaves them out of reproducible and cross builds by default.
    for feature in ["AVX", "AVX2", "BMI2", "F16C", "FMA", "SSE42"] {
        config.define(format!("GGML_{feature}"), "ON");
    }
    let built = config
        .profile("Release")
        .pic(true)
        .define("BUILD_SHARED_LIBS", "OFF")
        .define("CMAKE_INSTALL_LIBDIR", "lib")
        // On, a release would only run on processors like the one it was
        // built on.
        .define("GGML_NATIVE", "OFF")
        // ggml picks them by the C++ compiler and also passes them to the C
        // one, which can be another (GCC with Clang in release-linux.yml).
        .define("GGML_ALL_WARNINGS", "OFF")
        .define("GGML_OPENMP", "OFF")
        .define("GGML_METAL_NDEBUG", "ON")
        .build();
    println!("cargo:rustc-link-search=native={}/lib", built.display());
    for library in ["whisper", "ggml", "ggml-base", "ggml-cpu"] {
        println!("cargo:rustc-link-lib=static={library}");
    }
    match env::var("CARGO_CFG_TARGET_OS").as_deref() {
        Ok("macos") => {
            for library in ["ggml-blas", "ggml-metal"] {
                println!("cargo:rustc-link-lib=static={library}");
            }
            for framework in ["Accelerate", "Foundation", "Metal", "MetalKit"] {
                println!("cargo:rustc-link-lib=framework={framework}");
            }
            println!("cargo:rustc-link-lib=c++");
        }
        Ok("windows") => println!("cargo:rustc-link-lib=advapi32"),
        _ => println!("cargo:rustc-link-lib=stdc++"),
    }
}
