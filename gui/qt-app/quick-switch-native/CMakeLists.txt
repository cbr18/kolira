cmake_minimum_required(VERSION 3.20)
project(kolira_quick_switch_native LANGUAGES CXX)

find_package(Qt6 6.7 REQUIRED COMPONENTS Core Gui Network Qml Quick)
qt_add_executable(kolira-quick-switch-native
    main.cpp
    switch_controller.cpp
    switch_controller.h
)
set_target_properties(kolira-quick-switch-native PROPERTIES AUTOMOC ON)
target_compile_features(kolira-quick-switch-native PRIVATE cxx_std_17)
target_compile_options(kolira-quick-switch-native PRIVATE -Wall -Wextra -Wpedantic)
target_link_libraries(kolira-quick-switch-native PRIVATE
    Qt6::Core Qt6::Gui Qt6::Network Qt6::Qml Qt6::Quick
)
