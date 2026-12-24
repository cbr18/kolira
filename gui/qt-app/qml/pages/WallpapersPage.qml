pragma ComponentBehavior: Bound

import Components 1.0
import QtQuick
import QtQuick.Controls
import QtQuick.Dialogs as Dialogs
import QtQuick.Layouts
import org.kde.kirigami 2.20 as Kirigami

Kirigami.ScrollablePage {
    id: page

    objectName: "wallpapersPage"
    title: qsTr("Wallpapers")
    padding: Kirigami.Units.gridUnit
    property string operationMessage: ""
    property bool operationSucceeded: true
    readonly property var catalog: wallpaperController.catalog
    readonly property bool catalogActionsEnabled: wallpaperController.catalogReady && !wallpaperController.busy
    property int typeIndex: 0
    property bool showHidden: false
    readonly property var kinds: {
        const types = []
        for (const provider of catalog.providers || [])
            for (const type of provider.types)
                if (!types.includes(type)) types.push(type)
        return types
    }
    readonly property string selectedType: kinds[typeIndex] || ""
    readonly property var cards: (catalog.items || []).filter(
        card => card.type === selectedType && (showHidden || !card.hidden))
    readonly property bool hasActiveCard: (catalog.items || []).some(card => card.active)
    readonly property var scalingModes: {
        const provider = (catalog.providers || []).find(
            entry => entry.available && entry.types.includes(selectedType))
        return provider ? provider.capabilities.scaling || [] : []
    }

    function typeLabel(type) {
        switch (type) {
        case "image": return qsTr("Images")
        case "video": return qsTr("Videos")
        default: return type
        }
    }

    function statusText(card) {
        if (card.active) return qsTr("Active")
        if (card.hidden) return qsTr("Hidden")
        if (card.download && card.download.status === "running") return qsTr("Downloading")
        if (card.download && card.download.status === "unavailable") return qsTr("Source unavailable")
        if ((card.download && card.download.status === "error")
                || (!card.local_path && wallpaperController.catalogDownloadErrors[card.id]))
            return qsTr("Download failed")
        if (!card.provider_available) return qsTr("Requires a wallpaper plugin")
        if (card.local_path) return qsTr("Ready")
        return card.source.kind === "remote" ? qsTr("Not downloaded") : qsTr("File unavailable")
    }

    function refreshCatalog() {
        wallpaperController.openCatalog("")
    }

    Component.onCompleted: {
        wallpaperController.watchCatalog(visible)
        refreshCatalog()
    }
    onVisibleChanged: {
        wallpaperController.watchCatalog(visible)
        if (visible)
            wallpaperController.refreshCatalog()
    }
    Component.onDestruction: wallpaperController.watchCatalog(false)

    Connections {
        target: profileController
        function onActiveProfileChanged() { page.refreshCatalog() }
    }

    Timer {
        interval: 850
        repeat: true
        running: page.visible && (wallpaperController.catalogPostersPending || (page.catalog.items || []).some(
            card => card.download && card.download.status === "running"))
        onTriggered: wallpaperController.refreshCatalog()
    }

    Connections {
        target: wallpaperController
        function onCatalogAboutToChange() {
            gallery.savedTheme = page.catalog.theme || ""
            gallery.savedOffset = gallery.contentY - gallery.originY
            gallery.savedId = page.cards[gallery.currentIndex]?.id || ""
        }
        function onCatalogChanged() {
            if (gallery.savedTheme === page.catalog.theme)
                Qt.callLater(gallery.restorePosition)
        }
        function onOperationFinished(success, message) {
            page.operationSucceeded = success
            page.operationMessage = message
        }
    }

    ColumnLayout {
        spacing: Kirigami.Units.largeSpacing

        ActionFlow {
            Layout.fillWidth: true
            ComboBox {
                id: themePicker
                Accessible.name: qsTr("Theme collection")
                model: page.catalog.themes || []
                currentIndex: (page.catalog.themes || []).indexOf(
                    wallpaperController.catalogTheme || page.catalog.theme)
                onActivated: wallpaperController.openCatalog(currentText)
            }
            Button {
                text: qsTr("Add file…")
                icon.name: "document-open"
                enabled: page.catalogActionsEnabled && !!page.selectedType
                onClicked: {
                    filePicker.selection = wallpaperController.catalogSelection
                    filePicker.wallpaperType = page.selectedType
                    filePicker.open()
                }
            }
            Button {
                text: qsTr("Add link…")
                icon.name: "insert-link"
                enabled: page.catalogActionsEnabled && !!page.selectedType
                onClicked: {
                    linkDialog.selection = wallpaperController.catalogSelection
                    linkDialog.wallpaperType = page.selectedType
                    linkDialog.open()
                }
            }
            Button {
                text: qsTr("Open theme folder")
                icon.name: "folder-open"
                enabled: page.catalogActionsEnabled
                onClicked: wallpaperController.openThemeFolder()
            }
            CheckBox {
                text: qsTr("Show hidden")
                checked: page.showHidden
                onToggled: page.showHidden = checked
            }
        }

        RowLayout {
            Layout.fillWidth: true
            TabBar {
                id: tabs
                currentIndex: page.typeIndex
                onCurrentIndexChanged: if (currentIndex >= 0) page.typeIndex = currentIndex
                Repeater {
                    model: page.kinds
                    TabButton {
                        required property string modelData
                        text: page.typeLabel(modelData)
                    }
                }
            }
            Item { Layout.fillWidth: true }
            ComboBox {
                id: scaling
                visible: page.scalingModes.length > 0
                readonly property var ids: [""].concat(page.scalingModes)
                model: ids.map(mode => {
                    switch (mode) {
                    case "": return qsTr("Keep scaling")
                    case "crop": return qsTr("Crop")
                    case "fit": return qsTr("Fit")
                    case "stretch": return qsTr("Stretch")
                    case "tile": return qsTr("Tile")
                    case "tile_vertically": return qsTr("Tile vertically")
                    case "tile_horizontally": return qsTr("Tile horizontally")
                    case "center": return qsTr("Center")
                    default: return mode
                    }
                })
                Accessible.name: qsTr("Wallpaper scaling")
            }
        }

        ColumnLayout {
            id: wallpaperErrors
            Layout.fillWidth: true
            readonly property var entries: page.catalog.errors || []
            visible: wallpaperController.catalogReady && entries.length > 0

            Button {
                id: errorsToggle
                objectName: "wallpaperErrorsToggle"
                text: qsTr("Wallpaper errors (%1)").arg(wallpaperErrors.entries.length)
                icon.name: "dialog-warning"
                checkable: true
            }
            Repeater {
                model: errorsToggle.checked ? wallpaperErrors.entries : []
                delegate: ColumnLayout {
                    required property var modelData
                    Layout.fillWidth: true
                    Label {
                        Layout.fillWidth: true
                        text: modelData.title + " — " + qsTranslate("Core", modelData.reason)
                        textFormat: Text.PlainText
                        wrapMode: Text.Wrap
                    }
                    Label {
                        Layout.fillWidth: true
                        visible: text.length > 0
                        text: modelData.url || modelData.path || ""
                        textFormat: Text.PlainText
                        wrapMode: Text.Wrap
                    }
                    ActionFlow {
                        Layout.fillWidth: true
                        Button {
                            text: qsTr("Retry")
                            visible: modelData.retry
                            enabled: page.catalogActionsEnabled
                            onClicked: wallpaperController.catalogAction("download", {id: modelData.id})
                        }
                        Button {
                            text: qsTr("Copy link")
                            visible: !!modelData.url
                            onClicked: wallpaperController.copyWallpaperLink(modelData.url)
                        }
                    }
                }
            }
        }

        GridView {
            id: gallery
            objectName: "wallpaperGallery"
            property string savedTheme: ""
            property string savedId: ""
            property real savedOffset: 0

            function restorePosition() {
                if (savedTheme !== page.catalog.theme)
                    return
                forceLayout()
                const index = page.cards.findIndex(card => card.id === savedId)
                if (index >= 0)
                    currentIndex = index
                contentY = originY + Math.max(0, Math.min(savedOffset, contentHeight - height))
            }
            Layout.fillWidth: true
            Layout.preferredHeight: Math.min(3, Math.ceil(count / columns)) * cellHeight
            readonly property int columns: Math.max(1, Math.floor(width / (Kirigami.Units.gridUnit * 13)))
            cellWidth: width / columns
            cellHeight: Kirigami.Units.gridUnit * 13
            visible: wallpaperController.catalogReady && count > 0
            clip: true
            model: page.cards
            ScrollBar.vertical: ScrollBar {}
            delegate: Item {
                id: tile
                required property var modelData
                readonly property var card: modelData
                readonly property string poster: wallpaperController.catalogPosters[card.id] || ""
                readonly property var job: card.download
                readonly property bool downloading: !!job && job.status === "running"
                readonly property string downloadError: (job && job.error)
                    || wallpaperController.catalogDownloadErrors[card.id] || ""
                width: gallery.cellWidth
                height: gallery.cellHeight

                Frame {
                    anchors.fill: parent
                    anchors.margins: Kirigami.Units.smallSpacing

                    ColumnLayout {
                        anchors.fill: parent
                        Item {
                            Layout.fillWidth: true
                            Layout.fillHeight: true
                            Image {
                                id: posterImage
                                anchors.fill: parent
                                source: tile.poster
                                sourceSize.width: 420
                                sourceSize.height: 260
                                asynchronous: true
                                fillMode: Image.PreserveAspectFit
                            }
                            Kirigami.Icon {
                                anchors.centerIn: parent
                                width: Kirigami.Units.iconSizes.large
                                height: width
                                source: tile.card.type === "video" ? "video-x-generic" : "image-x-generic"
                                visible: posterImage.status !== Image.Ready
                            }
                        }
                        Label {
                            Layout.fillWidth: true
                            text: tile.card.title
                            textFormat: Text.PlainText
                            elide: Text.ElideRight
                            font.bold: tile.card.active
                        }
                        Label {
                            Layout.fillWidth: true
                            text: page.statusText(tile.card)
                            elide: Text.ElideRight
                            ToolTip.visible: statusHover.hovered && !!tile.downloadError
                            ToolTip.text: tile.downloadError
                            HoverHandler { id: statusHover }
                        }
                        ProgressBar {
                            Layout.fillWidth: true
                            visible: tile.downloading
                            indeterminate: tile.downloading && !tile.job.total
                            value: tile.downloading && tile.job.total ? tile.job.received / tile.job.total : 0
                            Accessible.name: qsTr("Download progress")
                        }
                        RowLayout {
                            Layout.fillWidth: true
                            Button {
                                Layout.fillWidth: true
                                visible: !tile.card.hidden
                                enabled: page.catalogActionsEnabled && (tile.downloading
                                    || (tile.card.local_path
                                        ? tile.card.provider_available && page.catalog.theme === page.catalog.active_theme
                                        : tile.card.source.kind === "remote"))
                                text: tile.downloading ? qsTr("Cancel")
                                    : tile.card.local_path ? qsTr("Apply")
                                    : tile.downloadError || (tile.job && tile.job.status === "cancelled")
                                        ? qsTr("Retry") : qsTr("Download")
                                onClicked: {
                                    if (tile.downloading) {
                                        wallpaperController.catalogAction("cancel", {id: tile.job.id})
                                    } else if (tile.card.local_path) {
                                        const mode = scaling.visible ? scaling.ids[scaling.currentIndex] : ""
                                        const args = {id: tile.card.id}
                                        if (mode) args.scaling = mode
                                        wallpaperController.catalogAction("apply", args)
                                    } else {
                                        wallpaperController.catalogAction("download", {id: tile.card.id})
                                    }
                                }
                            }
                            ToolButton {
                                icon.name: "media-playback-start"
                                Accessible.name: qsTr("Preview video")
                                visible: tile.card.type === "video" && !!tile.card.media
                                onClicked: {
                                    videoDialog.media = tile.card.media
                                    videoDialog.open()
                                }
                            }
                            ToolButton {
                                icon.name: "overflow-menu"
                                Accessible.name: qsTr("Wallpaper options")
                                enabled: page.catalogActionsEnabled
                                onClicked: options.open()
                                Menu {
                                    id: options
                                    Connections {
                                        target: wallpaperController
                                        function onCatalogSelectionChanged() { options.close() }
                                    }
                                    MenuItem {
                                        text: qsTr("Set as default")
                                        enabled: !tile.card.hidden && tile.card.id !== page.catalog.default_id
                                        onTriggered: wallpaperController.catalogAction("default", {id: tile.card.id})
                                    }
                                    MenuItem {
                                        text: tile.card.hidden ? qsTr("Show in collection") : qsTr("Hide from collection")
                                        visible: !tile.card.user
                                        onTriggered: wallpaperController.catalogAction("hide", {id: tile.card.id, hidden: !tile.card.hidden})
                                    }
                                    MenuItem {
                                        text: qsTr("Remove from collection")
                                        visible: tile.card.user
                                        onTriggered: wallpaperController.catalogAction("remove", {id: tile.card.id})
                                    }
                                    MenuItem {
                                        text: qsTr("Remove downloaded copy")
                                        visible: !!tile.card.local_path && tile.card.source.kind === "remote"
                                        enabled: !tile.card.active && !!tile.job
                                        onTriggered: wallpaperController.catalogAction("cache_remove", {id: tile.job.id})
                                    }
                                    MenuItem {
                                        text: qsTr("Source and attribution")
                                        visible: !!tile.card.metadata.original_url
                                        onTriggered: {
                                            attributionDialog.details = tile.card.metadata
                                            attributionDialog.open()
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }

        Label {
            Layout.fillWidth: true
            visible: wallpaperController.catalogReady && !gallery.visible
            text: qsTr("No wallpapers of this type in the collection.")
        }

        Button {
            text: qsTr("Manage video provider")
            icon.name: "system-software-install"
            visible: page.selectedType === "video"
            onClicked: applicationWindow().openDependenciesPage()
        }

        ActionFlow {
            Layout.fillWidth: true

            Button {
                text: qsTr("Previous")
                icon.name: "go-previous-view"
                enabled: !wallpaperController.busy
                onClicked: wallpaperController.prevWallpaper()
            }
            Button {
                text: qsTr("Pick Wallpaper…")
                icon.name: "image-x-generic"
                highlighted: true
                enabled: !wallpaperController.busy
                onClicked: wallpaperController.pickWallpaper()
            }
            Button {
                text: qsTr("Next")
                icon.name: "go-next-view"
                enabled: !wallpaperController.busy
                onClicked: wallpaperController.nextWallpaper()
            }
            Button {
                text: qsTr("Refresh")
                icon.name: "view-refresh"
                enabled: !wallpaperController.busy && !wallpaperController.refreshing
                onClicked: {
                    wallpaperController.refresh()
                    wallpaperController.refreshCatalog()
                }
            }
            BusyIndicator {
                running: wallpaperController.busy || wallpaperController.refreshing
                visible: running
            }
        }

        Kirigami.InlineMessage {
            Layout.fillWidth: true
            visible: page.operationMessage !== ""
            text: page.operationMessage
            type: page.operationSucceeded ? Kirigami.MessageType.Positive : Kirigami.MessageType.Error
        }

        Item {
            Layout.fillWidth: true
            Layout.preferredHeight: Math.min(Kirigami.Units.gridUnit * 24, width * 0.5625)
            visible: wallpaperController.currentWallpaper !== ""

            Image {
                id: preview
                objectName: "wallpaperPreview"
                anchors.fill: parent
                source: wallpaperController.currentWallpaper
                sourceSize.width: Kirigami.Units.gridUnit * 72
                sourceSize.height: Kirigami.Units.gridUnit * 48
                fillMode: Image.PreserveAspectFit
                asynchronous: true
                Accessible.role: Accessible.Graphic
                Accessible.name: qsTr("Current wallpaper")
            }
            BusyIndicator {
                objectName: "wallpaperPreviewBusy"
                anchors.centerIn: parent
                running: preview.status === Image.Loading
                visible: running
            }
            Label {
                objectName: "wallpaperPreviewError"
                anchors.centerIn: parent
                width: parent.width
                visible: preview.status === Image.Error
                text: qsTr("Wallpaper unavailable")
                horizontalAlignment: Text.AlignHCenter
                wrapMode: Text.WordWrap
            }
        }

        Label {
            Layout.fillWidth: true
            visible: !page.hasActiveCard && !wallpaperController.refreshing && wallpaperController.currentWallpaper === ""
            text: qsTr("No wallpaper information available.")
            wrapMode: Text.WordWrap
        }
    }

    Dialogs.FileDialog {
        id: filePicker
        property int selection
        property string wallpaperType
        title: qsTr("Add local wallpaper")
        currentFolder: page.catalog.library_url || ""
        nameFilters: wallpaperType === "video"
            ? [qsTr("Videos (*.mp4 *.webm *.mkv *.mov)")]
            : [qsTr("Images (*.png *.jpg *.jpeg *.webp *.bmp)")]
        onAccepted: {
            const path = selectedFile.toString()
            const title = decodeURIComponent(path.slice(path.lastIndexOf("/") + 1))
            wallpaperController.catalogAction("add", {type: wallpaperType, title: title,
                source: {kind: "local", path: path}}, selection)
        }
    }

    Dialog {
        id: linkDialog
        property int selection
        property string wallpaperType
        title: qsTr("Add wallpaper link")
        anchors.centerIn: parent
        modal: true
        standardButtons: Dialog.Cancel
        footer: DialogButtonBox {
            standardButtons: DialogButtonBox.Cancel
            onRejected: linkDialog.reject()
            Button {
                text: qsTr("Add")
                highlighted: true
                enabled: linkUrl.text.trim() !== "" && page.catalogActionsEnabled
                    && linkDialog.selection === wallpaperController.catalogSelection
                onClicked: linkDialog.accept()
            }
        }
        contentItem: ColumnLayout {
            TextField {
                id: linkTitle
                Layout.fillWidth: true
                placeholderText: qsTr("Title (optional)")
            }
            TextField {
                id: linkUrl
                Layout.fillWidth: true
                placeholderText: qsTr("HTTPS URL")
                inputMethodHints: Qt.ImhUrlCharactersOnly
            }
        }
        onAccepted: {
            wallpaperController.catalogAction("add", {type: wallpaperType,
                title: linkTitle.text.trim(), source: {kind: "remote", url: linkUrl.text.trim()}}, selection)
            linkTitle.clear()
            linkUrl.clear()
        }
    }

    Dialog {
        id: videoDialog
        property url media
        title: qsTr("Video preview")
        modal: true
        anchors.centerIn: parent
        width: Math.max(0, Math.min(page.width - Kirigami.Units.gridUnit * 2, 720))
        standardButtons: Dialog.Close
        contentItem: Item {
            implicitHeight: Math.min(videoDialog.availableWidth * 9 / 16, page.height * 0.7)
            Loader {
                id: videoLoader
                anchors.fill: parent
                active: videoDialog.visible
                onActiveChanged: {
                    if (active) setSource("WallpaperVideoPreview.qml", {media: videoDialog.media})
                }
            }
            Label {
                anchors.centerIn: parent
                visible: videoLoader.status === Loader.Error
                text: qsTr("Video preview unavailable")
            }
        }
    }

    Dialog {
        id: attributionDialog
        property var details: ({})
        title: qsTr("Source and attribution")
        modal: true
        anchors.centerIn: parent
        width: Math.min(page.width - Kirigami.Units.gridUnit * 2, 480)
        standardButtons: Dialog.Close
        contentItem: ColumnLayout {
            Label {
                Layout.fillWidth: true
                textFormat: Text.PlainText
                wrapMode: Text.WordWrap
                text: attributionDialog.details.attribution
                    || [attributionDialog.details.author, attributionDialog.details.license].filter(Boolean).join(" · ")
            }
            Button {
                text: qsTr("Open original source")
                enabled: !!attributionDialog.details.original_url
                onClicked: Qt.openUrlExternally(attributionDialog.details.original_url)
            }
        }
    }
}
