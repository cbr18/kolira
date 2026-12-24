import QtQuick
import QtQuick.Controls

import "CardGeometry.js" as Geometry

// The whole overlay: dimmed desktop, card carousel, closing wave, black
// apply screen with the real stages, and the reveal.
Item {
    id: root

    property bool primary: true
    property bool interactive: true

    readonly property string phase: quickSwitch.phase
    readonly property real cardScale: {
        var value = quickSwitch.settings.card_scale
        return (typeof value === "number" && value > 0) ? value : 1.0
    }
    readonly property real cardHeight: Math.round(root.height * 0.60 * root.cardScale)
    readonly property real cardWidth: Math.round(root.cardHeight * Geometry.widthFactor(
        quickSwitch.settings.card_shape))
    readonly property real spacing: Math.round(
        root.cardHeight * Geometry.spacingFactor(root.shape))
    // Space before the first card so it can reach the centre, and after the
    // last one for the same reason.
    readonly property real edgeInset: Math.max(
        0, Math.round((root.width - root.cardWidth) / 2 - root.spacing / 2))
    readonly property real dimOpacity: {
        var value = quickSwitch.settings.dim
        return (typeof value === "number") ? Math.max(0, Math.min(1, value)) : 0.72
    }
    readonly property string shape: quickSwitch.settings.card_shape || "rounded"
    readonly property var current: root.selectionVisible ? quickSwitch.current : ({})
    readonly property color accent: (current && current.accent) ? current.accent : "#8a8a94"
    readonly property real progressTrackWidth: Math.min(Math.round(root.width * 0.48), 420)
    readonly property string animationSpeed: quickSwitch.settings.animation_speed || "standard"
    readonly property int cardMotion: quickSwitch.reducedMotion ? 0
                                      : animationSpeed === "fast" ? 90 : animationSpeed === "smooth" ? 260 : 170
    readonly property int applyMotion: animationSpeed === "fast" ? 60
                                     : animationSpeed === "smooth" ? 250 : 120

    // Cards the user may see right now: a search filter over the full list.
    // A spacer at both ends keeps the first and last card able to reach the
    // centre — without them the ends stop at the screen edge.
    readonly property var visibleThemes: {
        var query = root.searchText.toLowerCase()
        var cards = []
        var themes = quickSwitch.themes || []
        for (var i = 0; i < themes.length; i++) {
            var theme = themes[i]
            if (theme && theme.name && theme.name.toLowerCase().indexOf(query) !== -1) {
                cards.push({"theme": theme, "index": i})
            }
        }
        return [{"spacer": true}].concat(cards, [{"spacer": true}])
    }
    readonly property bool selectionVisible: root.visibleThemes.some(
        item => item.index === quickSwitch.index)
    readonly property int activePosition: {
        for (var i = 0; i < root.visibleThemes.length; i++) {
            var item = root.visibleThemes[i]
            if (item && item.index === quickSwitch.index) return i
        }
        return 1
    }

    property string searchText: ""
    readonly property var download: root.current ? root.current.download : null
    readonly property bool downloading: !!download && download.status === "running"

    function wallpaperTypeLabel(kind) {
        if (kind === "image") return qsTr("Images")
        if (kind === "video") return qsTr("Videos")
        return kind
    }

    function wallpaperStatus() {
        if (!root.current || !root.current.id) return qsTr("No wallpapers of this type")
        if (root.current.active) return qsTr("Active")
        if (root.downloading) return qsTr("Downloading")
        if (root.download && root.download.status === "unavailable") return qsTr("Source unavailable")
        if (root.download && root.download.status === "error") return qsTr("Download failed")
        if (!root.current.provider_available) return qsTr("Requires a wallpaper plugin")
        if (root.current.local_path) return qsTr("Ready")
        return root.current.source.kind === "remote" ? qsTr("Not downloaded") : qsTr("File unavailable")
    }

    focus: true

    // ── desktop dimming ──────────────────────────────────────────────────────
    Rectangle {
        anchors.fill: parent
        color: "#000000"
        opacity: root.dimOpacity
        Behavior on opacity { NumberAnimation { duration: root.cardMotion } }
    }

    Rectangle {
        anchors.fill: parent
        opacity: 0.45
        gradient: Gradient {
            GradientStop { position: 0.0; color: "#000000" }
            GradientStop { position: 0.5; color: "#00000000" }
            GradientStop { position: 1.0; color: "#000000" }
        }
    }

    // ── carousel ─────────────────────────────────────────────────────────────
    ListView {
        id: carousel
        visible: root.primary
        anchors.horizontalCenter: parent.horizontalCenter
        anchors.verticalCenter: parent.verticalCenter
        anchors.verticalCenterOffset: -Math.round(root.height * 0.02)
        width: root.width
        height: Math.round(root.cardHeight * 1.5)
        orientation: ListView.Horizontal
        snapMode: ListView.SnapOneItem
        highlightRangeMode: ListView.StrictlyEnforceRange
        preferredHighlightBegin: Math.round((root.width - root.cardWidth) / 2)
        preferredHighlightEnd: Math.round((root.width - root.cardWidth) / 2)
        highlightMoveDuration: root.cardMotion
        highlightMoveVelocity: 600
        boundsBehavior: Flickable.StopAtBounds
        clip: false
        model: root.visibleThemes
        currentIndex: 0

        delegate: Item {
            id: slot
            width: (slot.modelData && slot.modelData.spacer)
                   ? root.edgeInset
                   : root.cardWidth + root.spacing
            height: carousel.height
            required property var modelData
            required property int index

            Loader {
                anchors.centerIn: parent
                active: !(slot.modelData && slot.modelData.spacer)

                sourceComponent: ThemeCard {
                    theme: slot.modelData ? slot.modelData.theme : ({})
                    posterOverride: quickSwitch.wallpaperMode
                        ? (quickSwitch.wallpaperPosters[theme.id] || "")
                        : (quickSwitch.themeThumbnails[theme.name] || undefined)
                    index: slot.modelData ? slot.modelData.index : 0
                    shape: root.shape
                    cardHeight: root.cardHeight
                    radius: Math.round(root.cardHeight * 0.045)
                    active: slot.modelData ? quickSwitch.index === slot.modelData.index : false
                    interactive: root.phase === "select" && root.primary
                    motionDuration: root.cardMotion
                    glowEnabled: quickSwitch.settings.glow !== false

                    opacity: active ? 1.0 : 0.55
                    scale: active ? 1.0 : 0.94
                    z: active ? 2 : 1

                    Behavior on opacity { NumberAnimation { duration: root.cardMotion } }
                    Behavior on scale { NumberAnimation { duration: root.cardMotion; easing.type: Easing.OutCubic } }
                }
            }
        }

        onMovingChanged: if (!moving) root.commitCarousel()
    }

    Connections {
        target: quickSwitch
        function onIndexChanged() { root.syncCarousel() }
    }

    Connections {
        target: root
        function onVisibleThemesChanged() {
            root.selectSearchMatch()
            root.syncCarousel()
        }
    }

    function selectSearchMatch() {
        if (root.primary && root.phase === "select" && root.searchText.length > 0
                && root.visibleThemes.length > 2
                && !root.visibleThemes.some(item => item.index === quickSwitch.index))
            quickSwitch.selectIndex(root.visibleThemes[1].index)
    }

    function stepVisible(delta) {
        if (!root.searchText.length) {
            quickSwitch.step(delta)
            return
        }
        var count = root.visibleThemes.length - 2
        if (count > 0) {
            var position = (root.activePosition - 1 + delta + count) % count + 1
            quickSwitch.selectIndex(root.visibleThemes[position].index)
        }
    }

    // Keep the selected card in the centre. `currentIndex` is also written by
    // flicking, so it is never bound — it is only re-applied here.
    function syncCarousel() {
        if (carousel.count === 0) return
        // Slots 0 and count-1 are the spacers.
        var last = Math.max(1, carousel.count - 2)
        var position = Math.max(1, Math.min(root.activePosition, last))
        if (carousel.currentIndex !== position) carousel.currentIndex = position
    }

    function commitCarousel() {
        var item = root.visibleThemes[carousel.currentIndex]
        if (item && !item.spacer && item.index !== quickSwitch.index) {
            quickSwitch.selectIndex(item.index)
        }
    }

    Row {
        anchors.left: parent.left
        anchors.leftMargin: Math.round(root.width * 0.04)
        anchors.top: parent.top
        anchors.topMargin: Math.round(root.height * 0.05)
        visible: quickSwitch.wallpaperMode && root.phase === "select" && root.primary
        spacing: 8
        Button {
            text: qsTr("Theme")
            highlighted: quickSwitch.wallpaperScope === "theme"
            onClicked: quickSwitch.selectWallpaperScope("theme")
        }
        Button {
            text: qsTr("All")
            highlighted: quickSwitch.wallpaperScope === "all"
            onClicked: quickSwitch.selectWallpaperScope("all")
        }
    }

    Row {
        anchors.horizontalCenter: parent.horizontalCenter
        anchors.top: parent.top
        anchors.topMargin: Math.round(root.height * 0.05)
        visible: quickSwitch.wallpaperMode && root.phase === "select" && root.primary
        spacing: 8
        Repeater {
            model: quickSwitch.wallpaperTypes
            Button {
                required property string modelData
                text: root.wallpaperTypeLabel(modelData)
                highlighted: modelData === quickSwitch.wallpaperType
                onClicked: quickSwitch.selectWallpaperType(modelData)
            }
        }
    }

    Column {
        anchors.horizontalCenter: parent.horizontalCenter
        anchors.bottom: parent.bottom
        anchors.bottomMargin: Math.round(root.height * 0.06)
        spacing: 8
        visible: root.phase === "select" && root.primary

        Text {
            anchors.horizontalCenter: parent.horizontalCenter
            text: root.searchText.length > 0
                  ? qsTr("Поиск: %1").arg(root.searchText)
                  : ((root.current && root.current.name) ? root.current.name : "")
            color: "#f2f2f4"
            font.pixelSize: 18
            textFormat: Text.PlainText
        }
        Label {
            anchors.horizontalCenter: parent.horizontalCenter
            visible: !quickSwitch.wallpaperMode && text.length > 0
            text: quickSwitch.status
            color: "#f2f2f4"
        }
        Label {
            anchors.horizontalCenter: parent.horizontalCenter
            visible: quickSwitch.wallpaperMode
            text: root.wallpaperStatus()
            color: "#f2f2f4"
            ToolTip.visible: hovered && !!root.download && !!root.download.error
            ToolTip.text: root.download && root.download.error ? root.download.error : ""
            HoverHandler { id: statusHover }
            property bool hovered: statusHover.hovered
        }
        ProgressBar {
            anchors.horizontalCenter: parent.horizontalCenter
            width: root.progressTrackWidth
            visible: quickSwitch.wallpaperMode && root.downloading
            indeterminate: root.downloading && !root.download.total
            value: root.downloading && root.download.total ? root.download.received / root.download.total : 0
            Accessible.name: qsTr("Download progress")
        }
        Button {
            anchors.horizontalCenter: parent.horizontalCenter
            visible: quickSwitch.wallpaperMode && !quickSwitch.previewOnly && !!root.current.id
                && (root.downloading || !!root.current.local_path || root.current.source.kind === "remote")
            enabled: root.downloading || !root.current.local_path || root.current.provider_available
            text: root.downloading ? qsTr("Cancel") : root.current.local_path ? qsTr("Apply")
                : root.download && root.download.error ? qsTr("Retry") : qsTr("Download")
            onClicked: {
                if (root.selectionVisible) {
                    if (root.downloading) quickSwitch.cancelWallpaperDownload()
                    else quickSwitch.confirm()
                }
            }
        }
        Text {
            anchors.horizontalCenter: parent.horizontalCenter
            text: quickSwitch.wallpaperMode
                  ? qsTr("← → select · Tab change type · Enter confirm · Esc close")
                  : quickSwitch.previewOnly
                  ? qsTr("Предпросмотр — тема не применяется")
                  : qsTr("← → выбор · Enter применить · Esc закрыть · печатайте для поиска")
            color: "#9a9aa4"
            font.pixelSize: 13
        }
    }

    // ── closing wave + blackout ──────────────────────────────────────────────
    // The wave is a full-screen shader: progress drives it, u_reveal flips it
    // between "paint the screen" and "open a hole". The blackout underneath is
        // the guarantee — even if the shader fails, the screen still reaches
    // full black before the Rust transaction starts.
    ShaderEffect {
        id: waveShader
        anchors.fill: parent
        fragmentShader: "shaders/wave.qsb"
        visible: false

        property real u_progress: 0
        property real u_reveal: 0
        property vector2d u_resolution: Qt.vector2d(root.width, root.height)
        property vector2d u_origin: Qt.point(0.5, 0.48)
        property vector3d u_accent: Qt.vector3d(root.accent.r, root.accent.g, root.accent.b)
        property vector3d u_c0: Qt.vector3d(colourAt(0).r, colourAt(0).g, colourAt(0).b)
        property vector3d u_c2: Qt.vector3d(colourAt(2).r, colourAt(2).g, colourAt(2).b)
    }

    function colourAt(index) {
        var list = (root.current && root.current.swatches) ? root.current.swatches : []
        if (list.length > index) {
            var value = Qt.color(list[index])
            if (value.valid) return value
        }
        return index === 0 ? "#101014" : root.accent
    }

    Rectangle {
        id: blackout
        anchors.fill: parent
        color: "#000000"
        opacity: 0
    }

    // ── apply screen ─────────────────────────────────────────────────────────
    ApplyScreen {
        id: applyScreen
        anchors.fill: parent
        opacity: 0
        visible: !quickSwitch.wallpaperMode && opacity > 0.01

        current: root.current
        accent: root.accent
        swatches: (root.current && root.current.swatches) ? root.current.swatches : []
        running: !quickSwitch.wallpaperMode
                 && root.phase === "applying"
                 && quickSwitch.animateApply
        stage: quickSwitch.stage
        statusText: quickSwitch.status.length > 0 ? quickSwitch.status : root.stageText
        trackWidth: root.progressTrackWidth

        Behavior on opacity { NumberAnimation { duration: quickSwitch.animateApply ? root.applyMotion : 0 } }
    }

    readonly property string stageText: {
        if (quickSwitch.stage === 0) return qsTr("Подготовка…")
        if (quickSwitch.stage === 1) return qsTr("Применение…")
        return qsTr("Готово")
    }

    // ── attention / error panel ──────────────────────────────────────────────
    Rectangle {
        id: panel
        anchors.centerIn: parent
        width: Math.min(Math.round(root.width * 0.5), 560)
        implicitHeight: panelColumn.implicitHeight + 48
        radius: 14
        color: "#15151b"
        border.color: "#3a3a44"
        border.width: 1
        visible: root.phase === "attention" || root.phase === "error"

        Column {
            id: panelColumn
            anchors.centerIn: parent
            width: parent.width - 48
            spacing: 14

            Text {
                width: parent.width
                text: root.phase === "error" ? qsTr("Не удалось применить") : qsTr("Тема требует внимания")
                color: "#f2f2f4"
                font.pixelSize: 20
                wrapMode: Text.WordWrap
            }

            Text {
                width: parent.width
                text: quickSwitch.message
                color: "#f0a0a0"
                font.pixelSize: 14
                wrapMode: Text.WordWrap
                visible: quickSwitch.message.length > 0
            }

            Repeater {
                model: quickSwitch.attention
                delegate: Text {
                    required property var modelData
                    width: panelColumn.width
                    text: "• " + modelData
                    color: "#c8c8d0"
                    font.pixelSize: 13
                    wrapMode: Text.WordWrap
                }
            }

            Row {
                spacing: 12
                Rectangle {
                    radius: 8
                    color: "#2a2a33"
                    implicitWidth: closeLabel.implicitWidth + 28
                    implicitHeight: 36
                    Text {
                        id: closeLabel
                        anchors.centerIn: parent
                        text: qsTr("Закрыть")
                        color: "#f2f2f4"
                        font.pixelSize: 14
                    }
                    MouseArea { anchors.fill: parent; onClicked: quickSwitch.dismiss() }
                }
                Rectangle {
                    radius: 8
                    color: "#2a2a33"
                    implicitWidth: koliraLabel.implicitWidth + 28
                    implicitHeight: 36
                    Text {
                        id: koliraLabel
                        anchors.centerIn: parent
                        text: qsTr("Открыть Kolira")
                        color: "#f2f2f4"
                        font.pixelSize: 14
                    }
                    MouseArea { anchors.fill: parent; onClicked: quickSwitch.openInKolira() }
                }
            }
        }
    }

    // ── phase plumbing ───────────────────────────────────────────────────────
    onPhaseChanged: root.runPhase(root.phase)

    function runPhase(phase) {
        if (phase === "closing") {
            // `closeAnimation` is an id, not a property: `root.closeAnimation`
            // is undefined and the animation would never start.
            closeAnimation.start()
            return
        }
        if (phase === "revealing") {
            // The black wave covers the screen; hide the apply screen before
            // it opens, otherwise it would show through the hole.
            applyScreen.opacity = 0
            revealAnimation.start()
            return
        }
        if (phase === "applying") {
            // A theme keeps the blackout for the whole transaction.
            applyScreen.opacity = quickSwitch.wallpaperMode ? 0 : 1
            return
        }
        // attention, error and select: lift the closing transition.
        waveShader.visible = false
        blackout.opacity = 0
        applyScreen.opacity = 0
    }

    // Closing: the wave spreads and the screen reaches full black before the
    // Rust transaction starts.
    SequentialAnimation {
        id: closeAnimation
        ScriptAction {
            script: {
                waveShader.visible = true
                waveShader.u_reveal = 0
                waveShader.u_progress = 0
                blackout.opacity = 0
            }
        }
        ParallelAnimation {
            NumberAnimation {
                target: waveShader
                property: "u_progress"
                from: 0
                to: 1
                duration: root.applyMotion
                easing.type: Easing.InCubic
            }
            NumberAnimation {
                target: blackout
                property: "opacity"
                from: 0
                to: 1
                duration: root.applyMotion
                easing.type: Easing.InCubic
            }
        }
        ScriptAction { script: { if (root.primary) quickSwitch.beginApply() } }
    }

    // Reveal: the wave opens a hole and the new desktop appears.
    SequentialAnimation {
        id: revealAnimation
        ScriptAction {
            script: {
                waveShader.u_reveal = 1
                waveShader.u_progress = 0
                waveShader.visible = true
            }
        }
        ParallelAnimation {
            NumberAnimation {
                target: waveShader
                property: "u_progress"
                from: 0
                to: 1
                duration: root.applyMotion
                easing.type: Easing.OutCubic
            }
            NumberAnimation {
                target: blackout
                property: "opacity"
                from: 1
                to: 0
                duration: root.applyMotion
                easing.type: Easing.OutCubic
            }
        }
        ScriptAction {
            script: {
                waveShader.visible = false
                if (root.primary) quickSwitch.finishReveal()
            }
        }
    }

    // ── input ────────────────────────────────────────────────────────────────
    function handleKey(event) {
        var phase = root.phase
        if (event.key === Qt.Key_Escape) {
            if (phase === "applying") {
                // A running transaction is never aborted by Esc (Q9).
                return
            }
            quickSwitch.dismiss()
            event.accepted = true
            return
        }
        if (phase !== "select") return
        if (event.key === Qt.Key_Left) {
            root.stepVisible(-1)
            event.accepted = true
        } else if (event.key === Qt.Key_Right) {
            root.stepVisible(1)
            event.accepted = true
        } else if ((event.key === Qt.Key_Backtab ||
                    (event.key === Qt.Key_Tab && event.modifiers & Qt.ShiftModifier))
                   && quickSwitch.wallpaperMode) {
            quickSwitch.selectWallpaperScope(quickSwitch.wallpaperScope === "theme" ? "all" : "theme")
            event.accepted = true
        } else if (event.key === Qt.Key_Tab && quickSwitch.wallpaperMode) {
            quickSwitch.nextWallpaperType()
            event.accepted = true
        } else if (event.key === Qt.Key_Return || event.key === Qt.Key_Enter) {
            if (root.visibleThemes.length > 2) {
                root.selectSearchMatch()
                quickSwitch.confirm()
            }
            event.accepted = true
        } else if (event.key === Qt.Key_Backspace) {
            root.searchText = root.searchText.slice(0, -1)
            event.accepted = true
        } else if (event.text && event.text.length === 1 && !event.modifiers) {
            root.searchText += event.text
            event.accepted = true
        }
    }

    Keys.onPressed: function(event) { handleKey(event) }

    WheelHandler {
        target: carousel
        acceptedDevices: PointerDevice.Mouse
        onWheel: function(event) {
            if (root.phase !== "select") return
            if (event.angleDelta.y > 0) root.stepVisible(-1)
            else if (event.angleDelta.y < 0) root.stepVisible(1)
        }
    }

    Component.onCompleted: root.forceActiveFocus()
}
