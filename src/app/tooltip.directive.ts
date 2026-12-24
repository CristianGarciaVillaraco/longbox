import {
  Directive,
  ElementRef,
  HostListener,
  Input,
  OnDestroy,
  Renderer2,
  inject,
} from '@angular/core';

/** Tooltip que se añade a <body> en vez de vivir dentro del propio
 *  botón — hace falta para el rail del lector, que tiene
 *  `overflow-y: auto` (necesario para no cortarse en ventanas
 *  reducidas) y por eso recorta cualquier `::after` que intente salir
 *  de su caja, por mucho `position: fixed`/`absolute` que lleve: el
 *  recorte de `overflow` afecta a los descendientes pase lo que pase,
 *  la única forma de escapar es no ser descendiente de verdad. */
@Directive({
  selector: '[appTooltip]',
  standalone: true,
})
export class TooltipDirective implements OnDestroy {
  @Input('appTooltip') text = '';
  @Input() tooltipSide: 'top' | 'bottom' | 'left' | 'right' = 'bottom';

  private readonly el = inject(ElementRef<HTMLElement>);
  private readonly renderer = inject(Renderer2);
  private tooltipEl: HTMLElement | null = null;

  @HostListener('mouseenter')
  @HostListener('focus')
  show(): void {
    if (!this.text || this.tooltipEl) return;
    const tooltip = this.renderer.createElement('div') as HTMLElement;
    this.renderer.addClass(tooltip, 'app-tooltip');
    this.renderer.setProperty(tooltip, 'textContent', this.text);
    this.renderer.appendChild(document.body, tooltip);
    this.tooltipEl = tooltip;
    this.position();
  }

  @HostListener('mouseleave')
  @HostListener('blur')
  hide(): void {
    if (this.tooltipEl) {
      this.renderer.removeChild(document.body, this.tooltipEl);
      this.tooltipEl = null;
    }
  }

  ngOnDestroy(): void {
    this.hide();
  }

  private position(): void {
    if (!this.tooltipEl) return;
    const rect = this.el.nativeElement.getBoundingClientRect();
    const tRect = this.tooltipEl.getBoundingClientRect();
    const gap = 8;
    let top: number;
    let left: number;

    switch (this.tooltipSide) {
      case 'left':
        top = rect.top + rect.height / 2 - tRect.height / 2;
        left = rect.left - tRect.width - gap;
        break;
      case 'right':
        top = rect.top + rect.height / 2 - tRect.height / 2;
        left = rect.right + gap;
        break;
      case 'top':
        top = rect.top - tRect.height - gap;
        left = rect.left + rect.width / 2 - tRect.width / 2;
        break;
      default:
        top = rect.bottom + gap;
        left = rect.left + rect.width / 2 - tRect.width / 2;
    }

    this.renderer.setStyle(this.tooltipEl, 'top', `${Math.round(top)}px`);
    this.renderer.setStyle(this.tooltipEl, 'left', `${Math.round(left)}px`);
  }
}
