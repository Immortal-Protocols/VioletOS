#!/usr/bin/env python3
"""Focused real-source identity/Git tests. Never launches the Mac app or a provider."""
import pathlib
import subprocess
import tempfile
import sys

ROOT = pathlib.Path(sys.argv[1]).resolve() if len(sys.argv) > 1 else pathlib.Path(__file__).resolve().parents[3]
VA = ROOT / 'companion/mac/VioletAgent'
TESTS = ROOT / 'companion/mac/Tests'
SOURCES = ('AgentIsolation BuildPlace UnifiedChatStore ChatDatabase TaskLifecycle AppLanguagePolicy '
           'BuildCardSource BuildCardActions ProjectCatalog ProjectHistory ProjectCoordinator '
           'ProjectSourceRestore ProjectFileWriter BuildCardHistory MacLocalChat West3DPhoneBuild AppBundleDelivery EmulatorCPIO').split()
with tempfile.TemporaryDirectory(prefix='violet-proposal-') as name:
    work = pathlib.Path(name)
    host = work / 'proposal-fixture'
    subprocess.run(['swiftc', '-swift-version', '5', *[str(VA / (s + '.swift')) for s in SOURCES],
                    str(TESTS / 'ChatProjectProposalHost.swift'), '-o', str(host)], check=True, timeout=90)
    subprocess.run([str(host), str(work / 'fixtures'), '/usr/bin/git'], check=True, timeout=90)
    router = work / 'router-fixture'
    subprocess.run(['swiftc', str(VA / 'ChatSendRouter.swift'), str(TESTS / 'ChatSendRouterHost.swift'),
                    '-o', str(router)], check=True, timeout=90)
    subprocess.run([str(router)], check=True, timeout=90)
