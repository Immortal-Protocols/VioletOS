#!/bin/sh
# From a freshly extracted Git source directory on macOS with Apple command line tools:
# /bin/sh ../build_git_helper.sh
# The resulting ./git is the sole executable to bundle. No install step.
set -eu
export PATH=/usr/bin:/bin
export MACOSX_DEPLOYMENT_TARGET=15.0
export GIT_CEILING_DIRECTORIES="$(cd .. && pwd -P)"
/usr/bin/make -j4 git CC=/usr/bin/clang prefix=/nonexistent \
    CFLAGS="-O2 -arch arm64" LDFLAGS="-arch arm64" \
    NO_HOMEBREW=1 NO_FINK=1 NO_DARWIN_PORTS=1 NO_OPENSSL=1 \
    NO_RUST=1 NO_CURL=1 NO_EXPAT=1 NO_GETTEXT=1 NO_TCLTK=1 NO_PERL=1 NO_PYTHON=1
/usr/bin/strip -x git
/usr/bin/codesign --force --sign - git
