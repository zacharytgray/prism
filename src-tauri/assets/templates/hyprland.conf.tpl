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
#
#
# This file is not a full hyprland configuration.
# It is intended to be included in your main hyprland.conf.

#######################################################
#                                                     #
#  Borders & Gaps                                     #
#                                                     #
#######################################################

$activeBorderColor = rgb({{ color6_strip }}) rgb({{ color6_strip }}) rgb({{ accent_strip }}) rgb({{ accent_strip }}) rgb({{ color2_strip }}) rgb({{ color2_strip }})
$inactiveBorderColor = rgba({{ color6_strip }}55)

general {
    col.active_border = $activeBorderColor
    col.inactive_border = $inactiveBorderColor
    border_size = 1
    gaps_in = 6
    gaps_out = 12
}

group {
    col.border_active = $activeBorderColor
    col.border_inactive = $inactiveBorderColor
}


#######################################################
#                                                     #
#  Decorations                                        #
#                                                     #
#######################################################

decoration {
    rounding = 12
    rounding_power = 2
    # active_opacity = 0.92
    # inactive_opacity = 0.88

    blur {

      enabled = true
      size = 7
      passes = 3
      noise = 0.06
      brightness = 0.6
      vibrancy = 0.25
      vibrancy_darkness = 0.8
    }
    shadow {
        enabled = true
        scale = 2.0
        range = 24
        render_power = 4

      }
  }

#######################################################
#                                                     #
#  Animations by @N1R4 (https://github.com/nirabyte)  #
#                                                     #
#######################################################

  animations {
  enabled = true

  bezier = smoothFlow, 0.25, 0.46, 0.45, 0.94
  bezier = liquidSnap, 0.68, -0.55, 0.265, 1.55
  bezier = appleSilk, 0.34, 1.56, 0.64, 1
  bezier = elasticPop, 0.175, 0.885, 0.32, 1.275

  animation = windows, 1, 2.0, smoothFlow, slide
  animation = windowsOut, 1, 2.0, smoothFlow, popin 80%
  animation = windowsIn, 1, 2.0, smoothFlow, slide

  animation = border, 1, 2.5, smoothFlow

  animation = workspaces, 1, 2.2, smoothFlow, slidevert
  animation = fade, 1, 1.5, smoothFlow

  animation = layers, 1, 2, elasticPop
}

# >>> prism looknfeel >>>
# (Prism appends the rendered look&feel region here at apply time.)
# <<< prism looknfeel <<<
