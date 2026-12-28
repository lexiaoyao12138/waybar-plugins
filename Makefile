.PHONY: help release
help:
	@echo "make release 将发布当前提交、安装签名包并重启桌面状态栏"
release:
	@rev=$$(git rev-parse HEAD) && \
		/usr/local/bin/lexiaoyao-release && \
		bash packaging/arch/update-desktop.sh "$$rev"
