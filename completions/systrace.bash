_systrace_complete() {
    local words="dashboard processes energy network audit boot benchmark compare snapshot report config doctor --help --json --once --interval --theme --eco --no-color --version"
    case "${COMP_WORDS[COMP_CWORD-1]}" in
        --theme) words="midnight monochrome nord catppuccin oled matrix cern" ;;
        snapshot) words="save diff" ;;
        *) case "${COMP_WORDS[*]}" in
           *" benchmark "*) words+=" --duration --name" ;;
           *" processes "*) words+=" --search --group --tree" ;;
           *" report "*) words+=" --output --anonymous" ;;
           *" network "*) words+=" --ping" ;;
           *" snapshot save "*) words+=" --anonymous" ;;
           esac ;;
    esac
    mapfile -t COMPREPLY < <(compgen -W "$words" -- "${COMP_WORDS[COMP_CWORD]}")
}
complete -F _systrace_complete systrace
