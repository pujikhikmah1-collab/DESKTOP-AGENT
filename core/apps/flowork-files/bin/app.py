#!/usr/bin/env python3
"""A compact, transparent folder and file browser for Flowork OS."""

import argparse
import sys
from pathlib import Path

from PyQt6.QtCore import QSize, Qt, QUrl
from PyQt6.QtGui import (
    QDesktopServices,
    QGuiApplication,
    QIcon,
    QKeySequence,
    QPainter,
    QPixmap,
    QShortcut,
)
from PyQt6.QtWidgets import (
    QApplication,
    QFrame,
    QGridLayout,
    QHBoxLayout,
    QLabel,
    QListWidget,
    QListWidgetItem,
    QMessageBox,
    QPushButton,
    QVBoxLayout,
    QWidget,
)

from listing import list_directory


APP_BACKGROUND = Path("/opt/floworkos/assets/flowork-glass-background.png")
WINDOW_SIZE = QSize(1066, 662)

STYLE = """
QWidget#rootWindow {
    color: #f3f6fb;
    background: transparent;
    font-family: "Inter", "Segoe UI", sans-serif;
}
QFrame#headerPanel {
    background-color: rgba(8, 17, 29, 0.12);
    border: 1px solid rgba(230, 241, 252, 0.22);
    border-radius: 14px;
}
QLabel#appTitle {
    color: #f7f9fc;
    font-size: 21px;
    font-weight: 700;
}
QLabel#currentPath, QLabel#status {
    color: #e4edf7;
    font-size: 12px;
}
QPushButton {
    color: #f5f8fc;
    background-color: rgba(8, 17, 29, 0.2);
    border: 1px solid rgba(230, 241, 252, 0.24);
    border-radius: 9px;
    min-width: 34px;
    min-height: 32px;
    font-size: 15px;
}
QPushButton:hover {
    background-color: rgba(230, 241, 252, 0.18);
}
QPushButton#imageCloseControl {
    background: transparent;
    border: none;
    min-width: 0;
    min-height: 0;
    padding: 0;
}
QPushButton#imageCloseControl:hover {
    background: transparent;
    border: none;
}
QListWidget {
    color: #f7f9fc;
    background-color: rgba(8, 17, 29, 0.08);
    border: none;
    outline: none;
    font-size: 14px;
}
QListWidget::item {
    min-height: 34px;
    padding: 5px 12px;
    border-bottom: 1px solid rgba(230, 241, 252, 0.08);
    border-radius: 8px;
}
QListWidget::item:hover {
    background-color: rgba(230, 241, 252, 0.12);
}
QListWidget::item:selected {
    background-color: rgba(74, 139, 202, 0.34);
}
QScrollBar:vertical {
    background: transparent;
    width: 9px;
    margin: 3px;
}
QScrollBar::handle:vertical {
    background: rgba(220, 235, 250, 0.32);
    border-radius: 4px;
    min-height: 25px;
}
QScrollBar::add-line:vertical, QScrollBar::sub-line:vertical {
    height: 0;
}
"""


class DraggableTitle(QLabel):
    def mousePressEvent(self, event):
        if event.button() == Qt.MouseButton.LeftButton:
            handle = self.window().windowHandle()
            if handle is not None and handle.startSystemMove():
                event.accept()
                return
        super().mousePressEvent(event)


class FileManagerWindow(QWidget):
    def __init__(self, start_path: Path):
        super().__init__(
            None,
            Qt.WindowType.Dialog | Qt.WindowType.FramelessWindowHint,
        )
        self.background = QPixmap(str(APP_BACKGROUND))
        if self.background.isNull():
            raise OSError(f"Could not load the required background: {APP_BACKGROUND}")

        self.current_path = Path.home()
        self.setObjectName("rootWindow")
        self.setAttribute(Qt.WidgetAttribute.WA_TranslucentBackground, True)
        self.setAttribute(Qt.WidgetAttribute.WA_NoSystemBackground, True)
        self.setAutoFillBackground(False)
        self.setWindowTitle("Flowork Files")
        self.setWindowIcon(QIcon.fromTheme("system-file-manager"))
        self.setFixedSize(WINDOW_SIZE)
        self.setStyleSheet(STYLE)

        self._build_ui()
        self._build_image_close_control()
        self.navigate(start_path)

        QShortcut(QKeySequence("Alt+Up"), self).activated.connect(self.go_up)
        QShortcut(QKeySequence("Escape"), self).activated.connect(self.close)

    def paintEvent(self, event):
        painter = QPainter(self)
        painter.drawPixmap(self.rect(), self.background)

    def _build_image_close_control(self):
        image_close = QPushButton(self)
        image_close.setObjectName("imageCloseControl")
        image_close.setAccessibleName("Close Flowork Files")
        image_close.setGeometry(39, 38, 22, 22)
        image_close.clicked.connect(self.close)
        image_close.raise_()

    def _build_ui(self):
        layout = QVBoxLayout(self)
        layout.setContentsMargins(52, 88, 52, 34)
        layout.setSpacing(8)

        header = QFrame()
        header.setObjectName("headerPanel")
        header_layout = QGridLayout(header)
        header_layout.setContentsMargins(9, 6, 9, 6)
        header_layout.setHorizontalSpacing(8)
        header_layout.setColumnStretch(0, 1)
        header_layout.setColumnStretch(1, 3)
        header_layout.setColumnStretch(2, 1)

        navigation = QHBoxLayout()
        navigation.setSpacing(5)
        self.up_button = self._button("↑", self.go_up, "Parent folder")
        self.home_button = self._button(
            "⌂", lambda: self.navigate(Path.home()), "Home folder"
        )
        navigation.addWidget(self.up_button)
        navigation.addWidget(self.home_button)
        navigation_widget = QWidget()
        navigation_widget.setLayout(navigation)
        navigation_widget.setMinimumWidth(92)
        header_layout.addWidget(navigation_widget, 0, 0)

        title = DraggableTitle("Flowork Files")
        title.setObjectName("appTitle")
        title.setAlignment(Qt.AlignmentFlag.AlignCenter)
        header_layout.addWidget(title, 0, 1)

        layout.addWidget(header)

        self.path_label = QLabel()
        self.path_label.setObjectName("currentPath")
        self.path_label.setAlignment(Qt.AlignmentFlag.AlignCenter)
        self.path_label.setTextInteractionFlags(
            Qt.TextInteractionFlag.TextSelectableByMouse
        )
        layout.addWidget(self.path_label)

        self.file_list = QListWidget()
        self.file_list.setIconSize(QSize(26, 26))
        self.file_list.setSelectionMode(
            QListWidget.SelectionMode.SingleSelection
        )
        self.file_list.itemDoubleClicked.connect(self._activate_item)
        layout.addWidget(self.file_list, 1)

        self.status_label = QLabel()
        self.status_label.setObjectName("status")
        self.status_label.setAlignment(Qt.AlignmentFlag.AlignCenter)
        layout.addWidget(self.status_label)

    @staticmethod
    def _button(text: str, callback, tooltip: str) -> QPushButton:
        button = QPushButton(text)
        button.setToolTip(tooltip)
        button.setCursor(Qt.CursorShape.PointingHandCursor)
        button.setFocusPolicy(Qt.FocusPolicy.NoFocus)
        button.clicked.connect(callback)
        return button

    def navigate(self, path: Path):
        destination = Path(path).expanduser()
        if not destination.exists() or not destination.is_dir():
            QMessageBox.warning(
                self,
                "Flowork Files",
                f"Folder not found or not accessible:\n{destination}",
            )
            return False
        destination = destination.resolve()
        try:
            entries = list_directory(destination)
        except OSError as error:
            QMessageBox.warning(self, "Flowork Files", str(error))
            return False

        self.current_path = destination
        self.path_label.setText(str(destination))
        self.path_label.setToolTip(str(destination))
        self.up_button.setEnabled(destination != destination.parent)
        self.file_list.clear()
        folders = 0
        for path_entry in entries:
            is_directory = path_entry.is_dir()
            folders += int(is_directory)
            icon_name = "folder" if is_directory else "text-x-generic"
            item = QListWidgetItem(
                QIcon.fromTheme(icon_name),
                path_entry.name,
            )
            item.setData(Qt.ItemDataRole.UserRole, str(path_entry))
            item.setToolTip(str(path_entry))
            self.file_list.addItem(item)

        file_count = len(entries) - folders
        self.status_label.setText(
            f"{folders} folders  ·  {file_count} files"
        )
        return True

    def go_up(self):
        if self.current_path != self.current_path.parent:
            self.navigate(self.current_path.parent)

    def _activate_item(self, item: QListWidgetItem):
        path = Path(item.data(Qt.ItemDataRole.UserRole))
        if path.is_dir():
            self.navigate(path)
        elif not QDesktopServices.openUrl(QUrl.fromLocalFile(str(path))):
            QMessageBox.warning(
                self,
                "Flowork Files",
                f"No application could open this file:\n{path}",
            )


def resolve_location(value: str | None) -> Path:
    if not value:
        return Path.home()
    url = QUrl(value)
    if url.isLocalFile():
        path = Path(url.toLocalFile()).expanduser()
    elif url.scheme():
        raise ValueError("Flowork Files currently supports local paths only.")
    else:
        path = Path(value).expanduser()
    if not path.exists():
        raise FileNotFoundError(path)
    if path.is_file():
        path = path.parent
    if not path.is_dir():
        raise NotADirectoryError(path)
    return path


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description="Flowork Files")
    parser.add_argument("location", nargs="?", help="Local folder or file to browse")
    parser.add_argument(
        "--check-health",
        action="store_true",
        help="Create the UI and exit without opening a desktop window",
    )
    args = parser.parse_args(argv)
    try:
        start_path = resolve_location(args.location)
        if not APP_BACKGROUND.is_file():
            raise FileNotFoundError(
                f"Required glass background not found: {APP_BACKGROUND}"
            )
    except (OSError, ValueError) as error:
        print(f"Flowork Files: {error}", file=sys.stderr)
        return 2

    app = QApplication(sys.argv[:1])
    app.setApplicationName("flowork-files")
    app.setApplicationDisplayName("Flowork Files")
    QGuiApplication.setDesktopFileName("flowork-files")
    app.setWindowIcon(QIcon.fromTheme("system-file-manager"))
    try:
        window = FileManagerWindow(start_path)
    except OSError as error:
        print(f"Flowork Files: {error}", file=sys.stderr)
        return 2

    window.show()
    if args.check_health:
        app.processEvents()
        window.close()
        print("HEALTH_OK: Flowork Files initialized.")
        return 0
    return app.exec()


if __name__ == "__main__":
    raise SystemExit(main())
