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
*/


@define-color selected-text {{ accent }};
@define-color text {{ foreground }};
@define-color base {{ background }};
@define-color border {{ accent }};
@define-color foreground {{ foreground }};
@define-color background {{ background }};

window {
  background-color: transparent;
  color: @text;
  border: none;
  padding: 0;
  box-shadow: none;
}

child {
  transition: background-color 0.16s cubic-bezier(0.2, 1.35, 0.35, 1);
}

child .item-box {
  transition: transform 0.18s cubic-bezier(0.2, 1.7, 0.35, 1);
  transform: translateX(0);
}

child:selected {
  background: alpha(@text, 0.07);
  border-radius: 12px;
}

child:selected .item-box {
  transform: translateX(8px);
}
