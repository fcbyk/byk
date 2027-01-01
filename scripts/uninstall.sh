#!/usr/bin/env bash
set -euo pipefail

FCBYK_HOME="${FCBYK_HOME:-}"
if [[ -z "${FCBYK_HOME}" ]]; then
  FCBYK_HOME="${HOME}/.fcbyk"
fi
case "${FCBYK_HOME}" in
  "~")   FCBYK_HOME="${HOME}" ;;
  "~/"*) FCBYK_HOME="${HOME}/${FCBYK_HOME#\~/}" ;;
esac
case "${FCBYK_HOME}" in
  /*) ;;
  *)
    echo "FCBYK_HOME must be an absolute path: ${FCBYK_HOME}" >&2
    exit 1
    ;;
esac

INSTALL_DIR="${FCBYK_HOME}/bin"
BIN="${INSTALL_DIR}/byk"
PATH_LINE="export PATH=\"${INSTALL_DIR}:\$PATH\""
REMOVED=false

# 只删安装的二进制：FCBYK_HOME 可能被 fcbyk 的其他项目共用，
# alias/ 里是用户别名、设置与依赖，不能整目录删除。
if [[ -e "$BIN" || -L "$BIN" ]]; then
  echo "Removing ${BIN} ..."
  rm -f "$BIN"
  rmdir "$INSTALL_DIR" 2>/dev/null || true
  REMOVED=true
else
  echo "${BIN} not found, skip."
fi

# Remove PATH and completion entries from shell configs
# Completion block markers live in src/builtin/completion/rc.rs: the two comment
# lines carry "byk cli completions", the body line carries "byk .completion".
COMPLETION_RE='byk (cli completions|\.completion|-c completion)'

for RC in "${HOME}/.zshrc" "${HOME}/.bashrc"; do
  if [[ -f "$RC" ]]; then
    if grep -qE "$COMPLETION_RE" "$RC" 2>/dev/null; then
      echo "Removing byk completion from ${RC} ..."
      if [[ "$(uname -s)" == "Darwin" ]]; then
        sed -i '' -E "/${COMPLETION_RE}/d" "$RC"
      else
        sed -i -E "/${COMPLETION_RE}/d" "$RC"
      fi
    fi

    if grep -qF "$PATH_LINE" "$RC" 2>/dev/null; then
      echo "Removing byk PATH from ${RC} ..."
      TMP_RC="${RC}.byk.tmp"
      awk -v target="$PATH_LINE" '
        {
          line = $0
          sub(/\r$/, "", line)
          if (line == "# byk") { marker = 1; next }
          if (marker && line == target) { marker = 0; next }
          if (marker) { print "# byk"; marker = 0 }
          print
        }
        END { if (marker) print "# byk" }
      ' "$RC" > "$TMP_RC" && mv "$TMP_RC" "$RC"
    fi
  fi
done

if $REMOVED; then
  echo ""
  echo "byk uninstalled successfully."
else
  echo "byk was not installed."
fi
echo "Kept ${FCBYK_HOME} (alias files, settings, and dependencies stay)."
