/*
*      dMMMMMP dMP dMP dMMMMMP dMMMMb dMMMMMMP
*     dMP     dMP dMP dMP     dMP dMP   dMP
*    dMMMP   dMP dMP dMMMP   dMP dMP   dMP
*   dMP      YMvAP" dMP     dMP dMP   dMP
*  dMMMMMP    VP"  dMMMMMP dMP dMP   dMP
*
*      dMP dMP .aMMMb  dMMMMb  dMP dMMMMMP .aMMMb  dMMMMb
*     dMP dMP dMP"dMP dMP.dMP amr   .dMP" dMP"dMP dMP dMP
*    dMMMMMP dMP dMP dMMMMK" dMP  .dMP"  dMP dMP dMP dMP
*   dMP dMP dMP.aMP dMP"AMF dMP .dMP"   dMP.aMP dMP dMP
*  dMP dMP  VMMMP" dMP dMP dMP dMMMMMP  VMMMP" dMP dMP
*
*
*/


@define-color background-color {{ background }};
@define-color border-color {{ accent }};
@define-color label {{ foreground }};
@define-color image {{ foreground }};
/* progress was #fab795 (color3/yellow) in EH */
@define-color progress {{ color3 }};

/* Cancel out Omarchy settings */
window:not(:backdrop),
window:backdrop {
    border: none;
    border-width: 0;
    border-radius: 0px;
    background-color: transparent;
    box-shadow: none;
    padding: 0px;
}


/* Draw a new background */
window:not(:backdrop) #container,
window:backdrop #container {
    border: 3px solid @border-color;
    border-radius: 16px;
    background-color: @background-color;
    padding: 12px;
    background-clip: padding-box;
    box-shadow: 2px 2px 9px 0px rgba(0, 0, 0, 0.8);
}
