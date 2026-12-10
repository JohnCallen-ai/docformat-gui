#!/bin/bash
# 安装 Windows 交叉编译工具链（mingw-w64）。云主机重建后需重跑本脚本。
set -e
if ! command -v x86_64-w64-mingw32-gcc >/dev/null 2>&1; then
  cat > /tmp/mirrors.list <<'L'
deb https://mirrors.tuna.tsinghua.edu.cn/ubuntu/ jammy main restricted universe multiverse
deb https://mirrors.tuna.tsinghua.edu.cn/ubuntu/ jammy-updates main restricted universe multiverse
deb https://mirrors.tuna.tsinghua.edu.cn/ubuntu/ jammy-backports main restricted universe multiverse
deb https://mirrors.tuna.tsinghua.edu.cn/ubuntu/ jammy-security main restricted universe multiverse
L
  sudo cp /tmp/mirrors.list /etc/apt/sources.list
  sudo rm -f /var/lib/apt/lists/lock /var/cache/apt/archives/lock /var/lib/dpkg/lock-frontend
  sudo apt-get update -qq
  sudo DEBIAN_FRONTEND=noninteractive apt-get install -y -qq mingw-w64
fi
command -v x86_64-w64-mingw32-gcc
