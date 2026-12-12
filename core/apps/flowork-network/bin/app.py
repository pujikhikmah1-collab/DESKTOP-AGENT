#!/usr/bin/env python3
"""Glass-style NetworkManager connection manager for Flowork OS."""

import argparse
import sys
from pathlib import Path

from PyQt6.QtCore import QSize, Qt, QTimer
from PyQt6.QtGui import QIcon, QImage, QKeySequence, QPainter, QPixmap, QShortcut
from PyQt6.QtWidgets import (
    QApplication,
    QFrame,
    QGridLayout,
    QHBoxLayout,
    QLabel,
    QMenu,
    QMessageBox,
    QPushButton,
    QScrollArea,
    QVBoxLayout,
    QWidget,
)

from network import (
    ConnectionProfile,
    NetworkManagerError,
    activate_connection,
    deactivate_connection,
    delete_connection,
    list_connections,
)


APP_BACKGROUND = Path("/opt/floworkos/assets/flowork-glass-background.png")
WINDOW_SIZE = QSize(1066, 662)


def prepare_background_frame(image: QImage, size: QSize = WINDOW_SIZE) -> QImage:
    return image.scaled(
        size,
        Qt.AspectRatioMode.IgnoreAspectRatio,
        Qt.TransformationMode.SmoothTransformation,
    )


STYLE = """
QWidget#rootWindow {
    color: #263846;
    background: qlineargradient(x1: 0, y1: 0, x2: 1, y2: 1,
        stop: 0 rgba(229, 241, 246, 0.98),
        stop: 1 rgba(189, 213, 224, 0.98));
    font-family: "Inter", "Segoe UI", sans-serif;
}
QFrame#headerPanel, QFrame#heroCard, QFrame#connectionCard {
    background-color: rgba(238, 247, 250, 0.64);
    border: 1px solid rgba(255, 255, 255, 0.78);
    border-radius: 16px;
}
QFrame#activeConnectionCard {
    background-color: rgba(220, 239, 244, 0.76);
    border: 1px solid rgba(148, 190, 202, 0.76);
    border-radius: 13px;
}
QFrame#emptyCard {
    background-color: rgba(238, 247, 250, 0.38);
    border: 1px dashed rgba(255, 255, 255, 0.72);
    border-radius: 13px;
}
QPushButton#imageWindowControl {
    background: transparent;
    border: none;
    min-width: 0;
    min-height: 0;
    padding: 0;
}
QPushButton#imageWindowControl:hover {
    background: transparent;
    border: none;
}
QLabel#appTitle {
    color: #253947;
    font-size: 21px;
    font-weight: 700;
}
QLabel#heroTitle {
    color: #263b49;
    font-size: 17px;
    font-weight: 700;
}
QLabel#heroDetail, QLabel#mutedText {
    color: #4a606f;
    font-size: 12px;
}
QLabel#sectionTitle {
    color: #2a404e;
    font-size: 15px;
    font-weight: 700;
}
QLabel#connectionName {
    color: #293d4b;
    font-size: 14px;
    font-weight: 650;
}
QLabel#connectionType, QLabel#footerText {
    color: #5a6e7c;
    font-size: 11px;
}
QLabel#networkIcon {
    color: #597b8b;
    font-size: 25px;
    font-weight: 600;
}
QLabel#onlineBadge {
    color: #31574f;
    background-color: rgba(208, 233, 225, 0.68);
    border: 1px solid rgba(174, 211, 199, 0.82);
    border-radius: 9px;
    padding: 5px 9px;
    font-size: 10px;
    font-weight: 700;
}
QLabel#offlineBadge {
    color: #506371;
    background-color: rgba(241, 247, 249, 0.64);
    border: 1px solid rgba(255, 255, 255, 0.76);
    border-radius: 9px;
    padding: 5px 9px;
    font-size: 10px;
    font-weight: 700;
}
QScrollArea {
    background: transparent;
    border: none;
}
QScrollArea::viewport, QWidget#connectionList {
    background-color: transparent;
}
QPushButton {
    color: #2c4351;
    background-color: rgba(243, 249, 251, 0.48);
    border: 1px solid rgba(255, 255, 255, 0.78);
    border-radius: 10px;
    min-height: 32px;
    padding: 0 12px;
    font-size: 12px;
    font-weight: 600;
}
QPushButton:hover {
    background-color: rgba(255, 255, 255, 0.78);
    border-color: rgba(127, 165, 181, 0.58);
}
QPushButton:pressed {
    background-color: rgba(205, 226, 234, 0.84);
}
QPushButton:disabled {
    color: rgba(44, 67, 81, 0.42);
    background-color: rgba(230, 239, 243, 0.30);
    border-color: rgba(255, 255, 255, 0.44);
}
QPushButton#primaryButton {
    color: #294453;
    background-color: rgba(211, 231, 238, 0.76);
    border-color: rgba(255, 255, 255, 0.92);
}
QPushButton#primaryButton:hover {
    background-color: rgba(235, 246, 249, 0.92);
}
QPushButton#smallButton {
    min-width: 34px;
    padding: 0 8px;
}
QMenu {
    color: #2c4351;
    background-color: rgba(239, 247, 250, 0.96);
    border: 1px solid rgba(255, 255, 255, 0.92);
    padding: 5px;
}
QMenu::item {
    padding: 8px 18px;
    border-radius: 5px;
}
QMenu::item:selected {
    background-color: rgba(193, 221, 231, 0.76);
}
QLineEdit, QComboBox, QSpinBox, QAbstractSpinBox {
    color: #293e4c;
    background-color: rgba(247, 251, 252, 0.72);
    border: 1px solid rgba(255, 255, 255, 0.86);
    border-radius: 8px;
    padding: 6px 9px;
    selection-background-color: rgba(153, 193, 207, 0.72);
}
QMessageBox {
    color: #293e4c;
    background-color: rgba(239, 247, 250, 0.96);
}
QScrollBar:vertical {
    background: transparent;
    width: 9px;
    margin: 3px;
}
QScrollBar::handle:vertical {
    background: rgba(94, 129, 147, 0.34);
    border-radius: 4px;
    min-height: 25px;
}
QScrollBar::add-line:vertical, QScrollBar::sub-line:vertical {
    height: 0;
}
"""


class NetworkWindow(QWidget):
    def __init__(self):
        super().__init__(
            None,
            Qt.WindowType.Dialog | Qt.WindowType.FramelessWindowHint,
        )
        self.background = QPixmap(str(APP_BACKGROUND))
        if self.background.isNull():
            raise OSError(f"Could not load the required background: {APP_BACKGROUND}")
        self.background_image = self.background.toImage()
        self.background_frame = prepare_background_frame(
            self.background_image, WINDOW_SIZE
        )

        self.profiles: dict[str, ConnectionProfile] = {}
        self.setObjectName("rootWindow")
        self.setAttribute(Qt.WidgetAttribute.WA_TranslucentBackground, True)
        self.setAttribute(Qt.WidgetAttribute.WA_NoSystemBackground, True)
        self.setAutoFillBackground(False)
        self.setWindowTitle("Flowork Network")
        self.setWindowIcon(QIcon.fromTheme("network-wired"))
        self.setFixedSize(WINDOW_SIZE)
        self.setStyleSheet(STYLE)

        self._build_ui()
        self._build_image_window_controls()
        self.refresh(show_errors=True)
        QShortcut(QKeySequence("Escape"), self).activated.connect(self.close)

        self.refresh_timer = QTimer(self)
        self.refresh_timer.setInterval(5000)
        self.refresh_timer.timeout.connect(self.refresh)
        self.refresh_timer.start()

    def paintEvent(self, event):
        painter = QPainter(self)
        painter.drawImage(self.rect(), self.background_frame)

    def _build_image_window_controls(self):
        controls = [
            (53, 48, self.close, "Close Flowork Network"),
        ]
        self.image_window_controls = []
        for source_x, source_y, callback, accessible_name in controls:
            button = QPushButton(self)
            button.setObjectName("imageWindowControl")
            button.setAccessibleName(accessible_name)
            button.clicked.connect(callback)
            self.image_window_controls.append((button, source_x, source_y))
        self._position_image_window_controls()

    def _position_image_window_controls(self):
        image_width = self.background.width()
        image_height = self.background.height()
        for button, source_x, source_y in self.image_window_controls:
            center_x = round(source_x * self.width() / image_width)
            center_y = round(source_y * self.height() / image_height)
            button.setGeometry(center_x - 11, center_y - 11, 22, 22)
            button.raise_()

    def resizeEvent(self, event):
        self.background_frame = prepare_background_frame(
            self.background_image, event.size()
        )
        if hasattr(self, "image_window_controls"):
            self._position_image_window_controls()
        super().resizeEvent(event)

    def _build_ui(self):
        layout = QVBoxLayout(self)
        layout.setContentsMargins(130, 88, 130, 78)
        layout.setSpacing(9)

        header = QFrame()
        header.setObjectName("headerPanel")
        header_layout = QGridLayout(header)
        header_layout.setContentsMargins(12, 6, 10, 6)
        header_layout.setColumnStretch(0, 1)
        header_layout.setColumnStretch(1, 3)
        header_layout.setColumnStretch(2, 1)

        title = QLabel("Network")
        title.setObjectName("appTitle")
        title.setAlignment(Qt.AlignmentFlag.AlignCenter)
        header_layout.addWidget(title, 0, 1)

        self.refresh_button = self._button(
            "↻", lambda: self.refresh(show_errors=True), "Refresh connections"
        )
        self.refresh_button.setObjectName("smallButton")
        self.refresh_button.setFixedWidth(38)
        header_layout.addWidget(
            self.refresh_button, 0, 0, alignment=Qt.AlignmentFlag.AlignLeft
        )
        layout.addWidget(header)

        self.hero_card = QFrame()
        self.hero_card.setObjectName("heroCard")
        hero_layout = QHBoxLayout(self.hero_card)
        hero_layout.setContentsMargins(16, 10, 16, 10)
        hero_layout.setSpacing(12)

        hero_icon = QLabel("⌁")
        hero_icon.setObjectName("networkIcon")
        hero_icon.setAlignment(Qt.AlignmentFlag.AlignCenter)
        hero_icon.setFixedWidth(42)
        hero_layout.addWidget(hero_icon)

        hero_text = QVBoxLayout()
        hero_text.setSpacing(3)
        self.hero_title = QLabel("Checking connection")
        self.hero_title.setObjectName("heroTitle")
        self.hero_detail = QLabel("Reading saved network profiles")
        self.hero_detail.setObjectName("heroDetail")
        hero_text.addWidget(self.hero_title)
        hero_text.addWidget(self.hero_detail)
        hero_layout.addLayout(hero_text, 1)

        self.status_badge = QLabel("...")
        self.status_badge.setObjectName("offlineBadge")
        self.status_badge.setAlignment(Qt.AlignmentFlag.AlignCenter)
        hero_layout.addWidget(self.status_badge, alignment=Qt.AlignmentFlag.AlignVCenter)
        layout.addWidget(self.hero_card)

        section = QHBoxLayout()
        section.setContentsMargins(2, 0, 2, 0)
        section_title = QLabel("Saved connections")
        section_title.setObjectName("sectionTitle")
        section.addWidget(section_title)
        section.addStretch(1)
        layout.addLayout(section)

        self.connection_scroll = QScrollArea()
        self.connection_scroll.setWidgetResizable(True)
        self.connection_scroll.setHorizontalScrollBarPolicy(
            Qt.ScrollBarPolicy.ScrollBarAlwaysOff
        )
        self.connection_scroll.viewport().setAttribute(
            Qt.WidgetAttribute.WA_TranslucentBackground, True
        )
        self.connection_scroll.viewport().setAutoFillBackground(False)
        self.connection_list = QWidget()
        self.connection_list.setObjectName("connectionList")
        self.connection_list.setAttribute(
            Qt.WidgetAttribute.WA_TranslucentBackground, True
        )
        self.connection_list.setAutoFillBackground(False)
        self.connection_layout = QVBoxLayout(self.connection_list)
        self.connection_layout.setContentsMargins(0, 0, 0, 0)
        self.connection_layout.setSpacing(8)
        self.connection_scroll.setWidget(self.connection_list)
        layout.addWidget(self.connection_scroll, 1)

        footer = QHBoxLayout()
        footer.setContentsMargins(2, 0, 2, 0)
        self.profile_count = QLabel("")
        self.profile_count.setObjectName("footerText")
        self.footer_status = QLabel("Managed by NetworkManager")
        self.footer_status.setObjectName("footerText")
        footer.addWidget(self.profile_count)
        footer.addStretch(1)
        footer.addWidget(self.footer_status)
        layout.addLayout(footer)

    @staticmethod
    def _button(text: str, callback, tooltip: str) -> QPushButton:
        button = QPushButton(text)
        button.setToolTip(tooltip)
        button.setCursor(Qt.CursorShape.PointingHandCursor)
        button.setFocusPolicy(Qt.FocusPolicy.NoFocus)
        button.clicked.connect(callback)
        return button

    def refresh(self, show_errors: bool = False):
        try:
            profiles = list_connections()
        except NetworkManagerError as error:
            self.profiles.clear()
            self.hero_title.setText("Connection status unavailable")
            self.hero_detail.setText(str(error))
            self.hero_detail.setToolTip(str(error))
            self.status_badge.setText("OFFLINE")
            self.status_badge.setObjectName("offlineBadge")
            self._refresh_badge_style()
            self.profile_count.setText("Network service error")
            self._clear_connections()
            self._show_empty_state("NetworkManager could not load profiles")
            if show_errors:
                QMessageBox.warning(self, "Flowork Network", str(error))
            return

        self.profiles = {profile.uuid: profile for profile in profiles}
        active_profile = next(
            (profile for profile in profiles if profile.active), None
        )
        if active_profile:
            self.hero_title.setText("You're connected")
            self.hero_detail.setText(
                f"{self._type_label(active_profile.kind)} · {active_profile.name}"
            )
            self.status_badge.setText("ONLINE")
            self.status_badge.setObjectName("onlineBadge")
        else:
            self.hero_title.setText("No active connection")
            self.hero_detail.setText("Choose a saved profile to connect")
            self.status_badge.setText("OFFLINE")
            self.status_badge.setObjectName("offlineBadge")
        self.hero_detail.setToolTip(self.hero_detail.text())
        self._refresh_badge_style()
        self.profile_count.setText(
            f"{len(profiles)} saved connection"
            f"{'' if len(profiles) == 1 else 's'}"
        )
        self._clear_connections()
        for profile in sorted(profiles, key=lambda item: item.name.casefold()):
            self.connection_layout.addWidget(self._connection_card(profile))
        if not profiles:
            self._show_empty_state("No saved connections yet")
        self.connection_layout.addStretch(1)

    @staticmethod
    def _type_label(kind: str) -> str:
        return {
            "802-11-wireless": "Wi-Fi",
            "802-3-ethernet": "Ethernet",
            "vpn": "VPN",
        }.get(kind, kind.replace("-", " ").title())

    def _refresh_badge_style(self):
        self.status_badge.style().unpolish(self.status_badge)
        self.status_badge.style().polish(self.status_badge)

    def _clear_connections(self):
        while self.connection_layout.count():
            item = self.connection_layout.takeAt(0)
            widget = item.widget()
            if widget is not None:
                widget.deleteLater()

    def _show_empty_state(self, message: str):
        empty_card = QFrame()
        empty_card.setObjectName("emptyCard")
        empty_layout = QVBoxLayout(empty_card)
        empty_layout.setContentsMargins(14, 14, 14, 14)
        empty_label = QLabel(message)
        empty_label.setObjectName("heroDetail")
        empty_label.setAlignment(Qt.AlignmentFlag.AlignCenter)
        empty_layout.addWidget(empty_label)
        self.connection_layout.addWidget(empty_card)

    def _connection_card(self, profile: ConnectionProfile) -> QFrame:
        card = QFrame()
        card.setObjectName(
            "activeConnectionCard" if profile.active else "connectionCard"
        )
        row = QHBoxLayout(card)
        row.setContentsMargins(12, 8, 10, 8)
        row.setSpacing(11)

        icon = QLabel(
            "◉"
            if profile.kind == "802-11-wireless"
            else "▣"
            if profile.kind == "802-3-ethernet"
            else "⇄"
        )
        icon.setObjectName("networkIcon")
        icon.setAlignment(Qt.AlignmentFlag.AlignCenter)
        icon.setFixedWidth(34)
        row.addWidget(icon)

        details = QVBoxLayout()
        details.setSpacing(3)
        name = QLabel(profile.name)
        name.setObjectName("connectionName")
        name.setTextInteractionFlags(Qt.TextInteractionFlag.TextSelectableByMouse)
        connection_type = QLabel(self._type_label(profile.kind))
        connection_type.setObjectName("connectionType")
        details.addWidget(name)
        details.addWidget(connection_type)
        row.addLayout(details, 1)

        status = QLabel("CONNECTED" if profile.active else "SAVED")
        status.setObjectName("onlineBadge" if profile.active else "offlineBadge")
        status.setAlignment(Qt.AlignmentFlag.AlignCenter)
        row.addWidget(status)

        connect_button = self._button(
            "Disconnect" if profile.active else "Connect",
            lambda _checked=False, uuid=profile.uuid: self.toggle_connection(uuid),
            "Disconnect" if profile.active else "Connect",
        )
        if not profile.active:
            connect_button.setObjectName("primaryButton")
        row.addWidget(connect_button)

        menu_button = self._button("⋯", lambda: None, "More connection options")
        menu_button.setObjectName("smallButton")
        menu_button.setFixedWidth(38)
        menu = QMenu(menu_button)
        forget_action = menu.addAction("Forget connection")
        forget_action.triggered.connect(
            lambda _checked=False, uuid=profile.uuid: self.forget_connection(uuid)
        )
        menu_button.setMenu(menu)
        row.addWidget(menu_button)
        return card

    def toggle_connection(self, uuid: str):
        profile = self.profiles.get(uuid)
        if profile is None:
            return
        try:
            if profile.active:
                deactivate_connection(profile.uuid)
            else:
                activate_connection(profile.uuid)
        except NetworkManagerError as error:
            QMessageBox.warning(self, "Flowork Network", str(error))
        self.refresh(show_errors=True)

    def forget_connection(self, uuid: str):
        profile = self.profiles.get(uuid)
        if profile is None:
            return
        warning = "This removes the saved profile from NetworkManager."
        if profile.active:
            warning += " The active connection will be disconnected."
        answer = QMessageBox.question(
            self,
            "Forget connection?",
            f"Forget “{profile.name}”?\n\n{warning}",
            QMessageBox.StandardButton.Yes | QMessageBox.StandardButton.No,
            QMessageBox.StandardButton.No,
        )
        if answer != QMessageBox.StandardButton.Yes:
            return
        try:
            delete_connection(profile.uuid)
        except NetworkManagerError as error:
            QMessageBox.warning(self, "Flowork Network", str(error))
        self.refresh(show_errors=True)


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description="Flowork Network")
    parser.add_argument(
        "--check-health",
        action="store_true",
        help="Create the UI and exit without opening a desktop window",
    )
    args = parser.parse_args(argv)
    if not APP_BACKGROUND.is_file():
        print(
            f"Flowork Network: required glass background not found: {APP_BACKGROUND}",
            file=sys.stderr,
        )
        return 2
    if args.check_health:
        try:
            list_connections()
        except NetworkManagerError as error:
            print(f"Flowork Network: {error}", file=sys.stderr)
            return 2

    app = QApplication(sys.argv[:1])
    app.setApplicationName("flowork-network")
    app.setApplicationDisplayName("Flowork Network")
    app.setDesktopFileName("flowork-network")
    app.setWindowIcon(QIcon.fromTheme("network-wired"))
    try:
        window = NetworkWindow()
    except OSError as error:
        print(f"Flowork Network: {error}", file=sys.stderr)
        return 2

    if args.check_health:
        app.processEvents()
        window.close()
        print("HEALTH_OK: Flowork Network initialized.")
        return 0

    window.show()
    return app.exec()


if __name__ == "__main__":
    raise SystemExit(main())
