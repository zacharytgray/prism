#      dMMMMMP dMP dMP dMMMMMP dMMMMb dMMMMMMP
#     dMP     dMP dMP dMP     dMP dMP   dMP
#    dMMMP   dMP dMP dMMMP   dMP dMP   dMP
#   dMP      YMvAP" dMP     dMP dMP   dMP
#  dMMMMMP    VP"  dMMMMMP dMP dMP   dMP
#
#      dMP dMP .aMMMb  dMMMMb  dMP dMMMMMP .aMMMb  dMMMMb
#     dMP dMP dMP"dMP dMP.dMP amr   .dMP" dMP"dMP dMP dMP
#    dMMMMMP dMP dMP dMMMMK" dMP  .dMP"  dMP dMP dMP dMP
#   dMP dMP dMP.aMP dMP"AMF dMP .dMP"   dMP.aMP dMP dMP
#  dMP dMP  VMMMP" dMP dMP dMP dMMMMMP  VMMMP" dMP dMP
#



# Main background, empty for terminal default, need to be empty if you want transparent background
theme[main_bg]="{{ background }}"

# Main text color
theme[main_fg]="{{ foreground }}"

# Title color for boxes
# Was #ee64ac (color5/magenta) in EH; preserved as color5 slot
theme[title]="{{ color5 }}"

# Highlight color for keyboard shortcuts
theme[hi_fg]="{{ accent }}"

# Background color of selected item in processes box
theme[selected_bg]="{{ color8 }}"

# Foreground color of selected item in processes box
theme[selected_fg]="{{ background }}"

# Color of inactive/disabled text
theme[inactive_fg]="{{ color8 }}"

# Misc colors for processes box including mini cpu graphs, details memory graph and details status text
theme[proc_misc]="{{ color3 }}"

# Box outline and divider line color
theme[cpu_box]="{{ accent }}"
theme[mem_box]="{{ color2 }}"
theme[net_box]="{{ color6 }}"
theme[proc_box]="{{ color5 }}"
theme[div_line]="{{ color8 }}"

# Gradient for all meters and graphs
theme[temp_start]="{{ color3 }}"
theme[temp_mid]="{{ color1 }}"
theme[temp_end]="{{ color9 }}"


theme[cpu_start]="{{ color6 }}"
theme[cpu_mid]="{{ accent }}"
theme[cpu_end]="{{ color2 }}"


theme[free_start]="{{ accent }}"
theme[free_mid]="{{ color6 }}"
theme[free_end]="{{ color14 }}"


theme[cached_start]="{{ color3 }}"
theme[cached_mid]="{{ color13 }}"
theme[cached_end]="{{ color9 }}"


theme[available_start]="{{ color2 }}"
theme[available_mid]="{{ color10 }}"
theme[available_end]="{{ accent }}"


theme[used_start]="{{ color3 }}"
theme[used_mid]="{{ color9 }}"
theme[used_end]="{{ color5 }}"


theme[download_start]="{{ color6 }}"
theme[download_mid]="{{ accent }}"
theme[download_end]="{{ color2 }}"


theme[upload_start]="{{ color3 }}"
theme[upload_mid]="{{ color9 }}"
theme[upload_end]="{{ color5 }}"
