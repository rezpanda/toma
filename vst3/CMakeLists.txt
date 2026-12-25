# VST3 sin GPL: clap-wrapper (MIT) alrededor del .clap ya hecho, con el SDK de VST3 3.8 (MIT).
# Lo construye tools/build_vst3.sh. En macOS el .clap va dentro del .vst3, como en el AU.
cmake_minimum_required(VERSION 3.21)

set(CMAKE_OSX_DEPLOYMENT_TARGET 11.0 CACHE STRING "macOS mínimo")
set(CMAKE_OSX_ARCHITECTURES "arm64;x86_64" CACHE STRING "Apple Silicon + Intel")
set(CMAKE_CXX_STANDARD 17)

project(toma-vst3 VERSION 0.1.0 LANGUAGES C CXX OBJC OBJCXX)

set(CLAP_WRAPPER_DOWNLOAD_DEPENDENCIES TRUE CACHE BOOL "")
include(FetchContent)
FetchContent_Declare(clap-wrapper
    GIT_REPOSITORY https://github.com/free-audio/clap-wrapper.git
    GIT_TAG 806bba0a5f792e3966b99c1561ab9952d3316d7c)
FetchContent_MakeAvailable(clap-wrapper)

set(V3_NAME "Toma" CACHE STRING "Nombre del .vst3")
set(V3_BUNDLE_ID "com.rezpanda.auto-sample" CACHE STRING "")
set(V3_CLAP "" CACHE PATH "El .clap que va dentro")
if (NOT EXISTS "${V3_CLAP}")
    message(FATAL_ERROR "Falta el .clap (${V3_CLAP})")
endif()

add_library(toma_vst3 MODULE)
target_add_vst3_wrapper(
    TARGET toma_vst3
    OUTPUT_NAME "${V3_NAME}"
    BUNDLE_IDENTIFIER "${V3_BUNDLE_ID}"
    BUNDLE_VERSION "${PROJECT_VERSION}"
    MACOS_EMBEDDED_CLAP_LOCATION "${V3_CLAP}"
)
# sin los 2096 parámetros de controles MIDI: el plugin solo usa notas (clap_wrapper.patch)
target_compile_definitions(toma_vst3-clap-wrapper-vst3-lib PRIVATE CLAP_WRAPPER_NO_MIDI_CC=1)
