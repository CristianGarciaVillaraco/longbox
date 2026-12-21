import { Component, computed, inject, OnInit } from '@angular/core';
import { Router, RouterLink } from '@angular/router';
import { LibraryService } from '../../library';
import { continueReadingTitleId, resolveCoverSrc, seriesReadFraction, sortSeriesForCatalog } from '../../series-progress';

function hashHue(text: string): number {
  let hash = 0;
  for (let i = 0; i < text.length; i++) {
    hash = (hash * 31 + text.charCodeAt(i)) >>> 0;
  }
  return hash % 360;
}

@Component({
  selector: 'app-library-page',
  imports: [RouterLink],
  templateUrl: './library-page.html',
  styleUrl: './library-page.css'
})
export class LibraryPage implements OnInit {
  protected readonly library = inject(LibraryService);
  private readonly router = inject(Router);

  protected readonly resolveCoverSrc = resolveCoverSrc;

  protected readonly cards = computed(() =>
    sortSeriesForCatalog(this.library.library()).map((series) => ({
      series,
      coverSrc: resolveCoverSrc(series.cover),
      fractionPercent: Math.round(seriesReadFraction(series) * 100),
      titleCount: series.titles.length,
      hue: hashHue(series.name)
    }))
  );

  ngOnInit(): void {
    void this.library.refresh();
  }

  async openSeries(seriesId: string): Promise<void> {
    const series = this.library.library().find((s) => s.id === seriesId);
    if (!series) return;
    const titleId = continueReadingTitleId(series);
    if (!titleId) return;
    await this.router.navigate(['/read', titleId]);
  }
}
