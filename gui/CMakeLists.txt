# The desktop GUI of Sharp-Data-Exchange: Qt 6 Widgets over the C library with its
# feature `io` (library.md, "Converting files").
#
#   cmake -S gui -B build/gui -G Ninja && cmake --build build/gui
#   ctest --test-dir build/gui
#   cmake --install build/gui --prefix <folder>      what the packages are made of ("Install")
#
# Cargo builds the library, with the cuasm checkout of `tools/pin-cuasm.sh --local` when
# there is one (tools/build-local.sh), in a target folder of its own: the emulators take
# target/release/libsharpdx.a, which has other features.
cmake_minimum_required(VERSION 3.21)
set(CMAKE_OSX_DEPLOYMENT_TARGET "15.8" CACHE STRING "Minimum macOS version")

get_filename_component(REPO ${CMAKE_CURRENT_SOURCE_DIR}/.. ABSOLUTE)
# One version with `sde`: the workspace's.
file(STRINGS ${REPO}/Cargo.toml version_line REGEX "^version = \"")
string(REGEX REPLACE "^version = \"([0-9.]+).*" "\\1" SDE_VERSION "${version_line}")
set_property(DIRECTORY APPEND PROPERTY CMAKE_CONFIGURE_DEPENDS ${REPO}/Cargo.toml)

project(SharpDataExchangeGui VERSION ${SDE_VERSION} LANGUAGES CXX)
if(NOT CMAKE_BUILD_TYPE AND NOT CMAKE_CONFIGURATION_TYPES)
  set(CMAKE_BUILD_TYPE RelWithDebInfo)
endif()
set(CMAKE_CXX_STANDARD 20)
set(CMAKE_CXX_STANDARD_REQUIRED ON)
if(APPLE)
  enable_language(OBJCXX)
  set(CMAKE_OBJCXX_STANDARD 20)
endif()
set(CMAKE_EXPORT_COMPILE_COMMANDS ON)

option(SDE_GUI_TESTS "Build the tests" ON)
find_package(Qt6 6.4 REQUIRED COMPONENTS Widgets)
if(SDE_GUI_TESTS)
  find_package(Qt6 REQUIRED COMPONENTS Test)
endif()
qt_standard_project_setup()
if(Qt6_VERSION VERSION_LESS 6.5)
  set(CMAKE_AUTOMOC_COMPILER_PREDEFINES OFF)
endif()

# ── libsharpdx ────────────────────────────────────────────────────────────
set(cargo_dir ${CMAKE_BINARY_DIR}/cargo)
set(cargo_out ${cargo_dir}/release)
# On Windows on ARM the installed Rust may be the x86_64 one, so CI names the target.
set(SDE_RUST_TARGET "" CACHE STRING "Rust target triple; empty: the one of the installed Rust")
if(SDE_RUST_TARGET)
  set(cargo_out ${cargo_dir}/${SDE_RUST_TARGET}/release)
  set(cargo_target --target ${SDE_RUST_TARGET})
endif()
if(WIN32)
  # The DLL: rustc links it itself. The static library would need import libraries that only
  # cargo finds (.github/scripts/package.sh). Cargo directly, as Git's sh has a link.exe of its
  # own in the PATH; so always with the pinned cuasm.
  set(sharpdx_lib ${cargo_out}/sharpdx.dll)
  set(sharpdx_implib ${cargo_out}/sharpdx.dll.lib)
  set(cargo_command cargo)
else()
  set(sharpdx_lib ${cargo_out}/libsharpdx.a)
  set(sharpdx_implib "")
  set(cargo_command sh ${REPO}/tools/build-local.sh)
endif()
# Cargo knows what is out of date, so it is asked at each build.
add_custom_target(sharpdx_build
  COMMAND ${CMAKE_COMMAND} -E env CARGO_TARGET_DIR=${cargo_dir}
          ${cargo_command} build --quiet --release -p sharpdx-ffi --features asm,io ${cargo_target}
  WORKING_DIRECTORY ${REPO}
  BYPRODUCTS ${sharpdx_lib} ${sharpdx_implib}
  USES_TERMINAL VERBATIM)
if(WIN32)
  add_library(sharpdx SHARED IMPORTED)
  set_target_properties(sharpdx PROPERTIES IMPORTED_IMPLIB ${sharpdx_implib})
else()
  add_library(sharpdx STATIC IMPORTED)
endif()
set_target_properties(sharpdx PROPERTIES
  IMPORTED_LOCATION ${sharpdx_lib}
  INTERFACE_INCLUDE_DIRECTORIES ${REPO}/include)
add_dependencies(sharpdx sharpdx_build)
# What the Rust standard library, the serial ports and audio need of the system.
if(APPLE)
  target_link_libraries(sharpdx INTERFACE "-framework IOKit" "-framework CoreFoundation" "-framework Foundation"
    "-framework CoreAudio" "-framework AudioToolbox" objc)
elseif(NOT WIN32)
  target_link_libraries(sharpdx INTERFACE pthread dl m asound udev)
endif()

# ── The application, as a library the tests use too ───────────────────────
add_library(sde_gui STATIC
  src/Jobs.cpp            src/Jobs.hpp            # work on a thread of its own
  src/Library.cpp         src/Library.hpp         # the C library in Qt's types
  src/Links.cpp           src/Links.hpp           # what is connected
  src/Place.cpp           src/Place.hpp           # a folder, a host drive or a floppy side
  src/Selection.cpp       src/Selection.hpp       # what fits all selected files (no widgets)
  src/Filter.cpp          src/Filter.hpp          # which files a list shows (no widgets)
  src/Theme.cpp           src/Theme.hpp           # colours, fonts, style sheet
  src/Widgets.cpp         src/Widgets.hpp         # panel, conversion card, faceplate
  src/FileTree.cpp        src/FileTree.hpp        # the source's and target's file list
  src/PlacePanel.cpp      src/PlacePanel.hpp      # From and To
  src/ChannelPanel.cpp    src/ChannelPanel.hpp    # what carries it, the form, the addresses
  src/BottomPanel.cpp     src/BottomPanel.hpp     # what happens, the command, the main button
  src/TransferPage.cpp    src/TransferPage.hpp    # the screen
  src/Converting.cpp      src/Sending.cpp         # its two halves: files, and devices
  src/Manager.cpp                                 # the drives of a PC-1600
  src/Settings.cpp        src/Settings.hpp        # the dialog
  src/MainWindow.cpp      src/MainWindow.hpp)
if(APPLE)
  target_sources(sde_gui PRIVATE src/FolderOrImage.mm src/FolderOrImage.hpp)   # the Mac's dialog for both
  set_source_files_properties(src/FolderOrImage.mm PROPERTIES COMPILE_OPTIONS -fobjc-arc)
  target_link_libraries(sde_gui PUBLIC "-framework AppKit")
endif()
target_include_directories(sde_gui PUBLIC src)
target_compile_definitions(sde_gui PUBLIC SDE_VERSION="${PROJECT_VERSION}")
target_link_libraries(sde_gui PUBLIC Qt6::Widgets sharpdx)
if(NOT MSVC)
  target_compile_options(sde_gui PRIVATE -Wall -Wextra)
endif()
file(GLOB assets RELATIVE ${CMAKE_CURRENT_SOURCE_DIR} CONFIGURE_DEPENDS fonts/*.ttf faceplates/*.jpg)
qt_add_resources(sde_gui assets PREFIX / FILES ${assets})
# The window's icon (macOS takes the bundle's)
qt_add_resources(sde_gui icon PREFIX / BASE packaging/linux FILES packaging/linux/sharp-data-exchange.png)

qt_add_executable(Sharp-Data-Exchange MACOSX_BUNDLE WIN32 src/main.cpp)
target_link_libraries(Sharp-Data-Exchange PRIVATE sde_gui)
set_target_properties(Sharp-Data-Exchange PROPERTIES
  # With the reason for using the microphone input: without it macOS ends the application.
  MACOSX_BUNDLE_INFO_PLIST ${CMAKE_CURRENT_SOURCE_DIR}/Info.plist.in
  MACOSX_BUNDLE_ICON_FILE AppIcon
  MACOSX_BUNDLE_COPYRIGHT "Copyright (C) 2026 Martin Erzberger"
  MACOSX_BUNDLE_BUNDLE_NAME "Sharp-Data-Exchange"
  MACOSX_BUNDLE_GUI_IDENTIFIER ch.erzberger.sharp-data-exchange
  MACOSX_BUNDLE_BUNDLE_VERSION ${PROJECT_VERSION}
  MACOSX_BUNDLE_SHORT_VERSION_STRING ${PROJECT_VERSION})

# The licences of the application, of Qt and of the fonts go with every package.
set(licences ${REPO}/LICENSE ${CMAKE_CURRENT_SOURCE_DIR}/THIRD-PARTY-NOTICES.md
  ${CMAKE_CURRENT_SOURCE_DIR}/licenses/LGPL-3.0.txt ${CMAKE_CURRENT_SOURCE_DIR}/fonts/Archivo-OFL.txt
  ${CMAKE_CURRENT_SOURCE_DIR}/fonts/BarlowCondensed-OFL.txt ${CMAKE_CURRENT_SOURCE_DIR}/fonts/IBMPlexMono-OFL.txt)
if(APPLE)
  set(icons ${CMAKE_CURRENT_SOURCE_DIR}/packaging/macos/AppIcon.icns ${CMAKE_CURRENT_SOURCE_DIR}/packaging/macos/Assets.car)
  target_sources(Sharp-Data-Exchange PRIVATE ${icons} ${licences})
  set_source_files_properties(${icons} PROPERTIES MACOSX_PACKAGE_LOCATION Resources)
  set_source_files_properties(${licences} PROPERTIES MACOSX_PACKAGE_LOCATION Resources/licenses)
elseif(WIN32)
  target_sources(Sharp-Data-Exchange PRIVATE packaging/windows/sharp-data-exchange.rc)
  # Beside the programs of the build folder, the tests among them
  add_custom_command(TARGET Sharp-Data-Exchange POST_BUILD
    COMMAND ${CMAKE_COMMAND} -E copy_if_different ${sharpdx_lib} $<TARGET_FILE_DIR:Sharp-Data-Exchange> VERBATIM)
endif()

# ── Install: what the packages are made of (packaging/) ───────────────────
#   macOS    Sharp-Data-Exchange.app; its Qt is the one it was built with until macdeployqt
#   Windows  Sharp-Data-Exchange\ with Qt's DLLs (windeployqt) and licenses\
#   Linux    bin/, share/applications, share/icons, share/doc/sharp-data-exchange
if(APPLE)
  set_target_properties(Sharp-Data-Exchange PROPERTIES INSTALL_RPATH_USE_LINK_PATH TRUE)
  install(TARGETS Sharp-Data-Exchange BUNDLE DESTINATION .)
elseif(WIN32)
  install(TARGETS Sharp-Data-Exchange RUNTIME DESTINATION Sharp-Data-Exchange)
  install(FILES ${sharpdx_lib} DESTINATION Sharp-Data-Exchange)
  install(FILES ${licences} DESTINATION Sharp-Data-Exchange/licenses)
  find_program(WINDEPLOYQT windeployqt HINTS "${QT6_INSTALL_PREFIX}/${QT6_INSTALL_BINS}" REQUIRED)
  install(CODE "execute_process(COMMAND \"${WINDEPLOYQT}\" --release --compiler-runtime
                  \"\${CMAKE_INSTALL_PREFIX}/Sharp-Data-Exchange/Sharp-Data-Exchange.exe\" COMMAND_ERROR_IS_FATAL ANY)")
else()
  include(GNUInstallDirs)
  install(TARGETS Sharp-Data-Exchange RUNTIME DESTINATION ${CMAKE_INSTALL_BINDIR})
  install(FILES ${licences} DESTINATION ${CMAKE_INSTALL_DATADIR}/doc/sharp-data-exchange)
  install(FILES packaging/linux/sharp-data-exchange.desktop DESTINATION ${CMAKE_INSTALL_DATADIR}/applications)
  install(FILES packaging/linux/sharp-data-exchange.png DESTINATION ${CMAKE_INSTALL_DATADIR}/icons/hicolor/256x256/apps)
endif()

# ── Tests ─────────────────────────────────────────────────────────────────
if(NOT SDE_GUI_TESTS)
  return()
endif()
enable_testing()
foreach(name selection_test places_test convert_test transfer_test manager_test settings_test)
  qt_add_executable(${name} tests/${name}.cpp tests/Screen.hpp)
  target_link_libraries(${name} PRIVATE sde_gui Qt6::Test)
  if(WIN32)
    # There QtTest writes to the debugger's output, not to the console.
    add_test(NAME ${name} COMMAND ${name} -o ${name}.txt,txt)
    target_compile_options(${name} PRIVATE /wd4715)   # qFatal doesn't return
  else()
    add_test(NAME ${name} COMMAND ${name})
  endif()
  # On the Mac with the style of the program: offscreen takes another one, with other sizes.
  set_tests_properties(${name} PROPERTIES TIMEOUT 60
                       ENVIRONMENT "QT_QPA_PLATFORM=offscreen$<$<PLATFORM_ID:Darwin>:;QT_STYLE_OVERRIDE=macos>")
endforeach()
