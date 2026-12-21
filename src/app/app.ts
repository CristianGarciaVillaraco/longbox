import { Component, signal } from '@angular/core';
import { RouterOutlet } from '@angular/router';
import { LucideLibraryBig } from '@lucide/angular';

@Component({
  selector: 'app-root',
  imports: [RouterOutlet, LucideLibraryBig],
  templateUrl: './app.html',
  styleUrl: './app.css'
})
export class App {
  protected readonly title = signal('Longbox');
}
