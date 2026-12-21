import { Component, inject, OnInit } from '@angular/core';
import { RouterLink } from '@angular/router';
import { LibraryService } from '../../library';

@Component({
  selector: 'app-library-page',
  imports: [RouterLink],
  templateUrl: './library-page.html',
  styleUrl: './library-page.css'
})
export class LibraryPage implements OnInit {
  protected readonly library = inject(LibraryService);

  ngOnInit(): void {
    void this.library.refresh();
  }
}
