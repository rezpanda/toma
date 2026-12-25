# Audio Unit (AUv2) para Logic y GarageBand, y para tocarlo con AVAudioEngine (tools/au_play.swift).
#
# nih-plug no genera AU: clap-wrapper (free-audio) mete el .clap dentro de un .component y traduce
# AU ↔ CLAP. Aquí no se compila DSP; se usa el .clap ya hecho. Lo construye tools/build_au.sh, que
# pasa el nombre y los códigos.
cmake_minimum_required(VERSION 3.21)

set(CMAKE_OSX_DEPLOYMENT_TARGET 11.0 CACHE STRING "macOS mínimo")
set(CMAKE_OSX_ARCHITECTURES "arm64;x86_64" CACHE STRING "Apple Silicon + Intel")
set(CMAKE_CXX_STANDARD 17)

project(toma-au VERSION 0.1.0 LANGUAGES C CXX OBJC OBJCXX)

set(CLAP_WRAPPER_DOWNLOAD_DEPENDENCIES TRUE CACHE BOOL "")
include(FetchContent)
FetchContent_Declare(clap-wrapper
    GIT_REPOSITORY https://github.com/free-audio/clap-wrapper.git
    GIT_TAG 806bba0a5f792e3966b99c1561ab9952d3316d7c)
FetchContent_MakeAvailable(clap-wrapper)

# Los códigos de 4 letras no se cambian nunca una vez
# publicados (Logic los guarda en los proyectos); el de fabricante necesita alguna mayúscula.
set(AU_NAME "Toma" CACHE STRING "Nombre del .component")
set(AU_BUNDLE_ID "com.rezpanda.auto-sample" CACHE STRING "")
set(AU_SUBTYPE "AtSm" CACHE STRING "Código de subtipo")
set(AU_CLAP "" CACHE PATH "El .clap que va dentro")
if (NOT EXISTS "${AU_CLAP}")
    message(FATAL_ERROR "Falta el .clap (${AU_CLAP}): antes, cargo xtask bundle-universal <crate> --release")
endif()

add_library(toma_auv2 MODULE)
target_add_auv2_wrapper(
    TARGET toma_auv2
    OUTPUT_NAME "${AU_NAME}"
    BUNDLE_IDENTIFIER "${AU_BUNDLE_ID}"
    BUNDLE_VERSION "${PROJECT_VERSION}"
    INSTRUMENT_TYPE "aumu"
    MANUFACTURER_NAME "La Noche Audio"
    MANUFACTURER_CODE "Rzpd"
    SUBTYPE_CODE "${AU_SUBTYPE}"
    MACOS_EMBEDDED_CLAP_LOCATION "${AU_CLAP}"
)
