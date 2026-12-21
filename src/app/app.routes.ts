import { Routes } from '@angular/router';
import { AddLibraryPage } from './pages/add-library-page/add-library-page';
import { LibraryPage } from './pages/library-page/library-page';
import { ReaderPage } from './pages/reader-page/reader-page';
import { SeriesPage } from './pages/series-page/series-page';

export const routes: Routes = [
  { path: '', component: LibraryPage },
  { path: 'add', component: AddLibraryPage },
  { path: 'series/:id', component: SeriesPage },
  { path: 'read/:id', component: ReaderPage }
];
