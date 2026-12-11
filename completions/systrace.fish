complete -c systrace -f -n "__fish_use_subcommand" -a "dashboard processes energy network audit boot benchmark compare snapshot report config doctor"
complete -c systrace -f -n "__fish_seen_subcommand_from snapshot" -a "save diff"
complete -c systrace -l theme -x -a "midnight monochrome nord catppuccin oled matrix cern"
for opt in help json once eco no-color version group tree anonymous
    complete -c systrace -l $opt -f
end
for opt in interval duration name search ping output
    complete -c systrace -l $opt -r
end
