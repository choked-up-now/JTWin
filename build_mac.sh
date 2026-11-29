#!/bin/bash
# Copyright (C) 2026 choked-up-now
# SPDX-License-Identifier: AGPL-3.0-only

set -e

# 读取版本号
VERSION=$(grep '^version = ' Cargo.toml | head -n 1 | cut -d '"' -f 2)
echo "========================================="
echo " 汲湍 (JiTuan) macOS Build Pipeline v$VERSION"
echo "========================================="

echo "-> 正在编译所有 Rust 产物..."
cargo build --release --features full

APP_NAME="JiTuan.app"
APP_DIR="target/release/$APP_NAME"
echo "-> 正在组装原生 App Bundle..."

rm -rf "$APP_DIR"
mkdir -p "$APP_DIR/Contents/MacOS"
mkdir -p "$APP_DIR/Contents/Resources"

cp target/release/jituan "$APP_DIR/Contents/MacOS/"
cp target/release/jituan-gui "$APP_DIR/Contents/MacOS/"
cp target/release/jituan-http "$APP_DIR/Contents/MacOS/"
cp target/release/jituan-p2p "$APP_DIR/Contents/MacOS/"
cp target/release/jituan-ftp "$APP_DIR/Contents/MacOS/"
cp target/release/jituan-hash "$APP_DIR/Contents/MacOS/"
cp target/release/jituan-cli "$APP_DIR/Contents/MacOS/"

cp installer/Info.plist "$APP_DIR/Contents/Info.plist"
chmod +x "$APP_DIR/Contents/MacOS/"*

echo "-> 正在生成安装镜像 (.dmg)..."
DMG_NAME="target/release/JiTuan-v${VERSION}-macOS.dmg"

if command -v create-dmg &> /dev/null; then
    create-dmg \
      --volname "JiTuan Installer" \
      --window-size 600 400 \
      --icon-size 100 \
      --icon "$APP_NAME" 150 190 \
      --hide-extension "$APP_NAME" \
      --app-drop-link 450 185 \
      "$DMG_NAME" \
      "$APP_DIR"
    echo "[成功] DMG 已生成: $DMG_NAME"
else
    echo "[警告] 未找到 create-dmg 工具 (可通过 brew install create-dmg 安装)。"
    echo "仅生成 .app 应用包，请手动在 Finder 中查看: $APP_DIR"
fi

echo "========================================="
echo "构建完成！"
echo "========================================="