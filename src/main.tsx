import React, { Suspense } from 'react';
import ReactDOM from 'react-dom/client';

const isSettingsWindow = window.location.hash === '#settings';

const RootView = isSettingsWindow
  ? React.lazy(() => import('./settings/SettingsApp'))
  : React.lazy(() => import('./App'));

ReactDOM.createRoot(document.getElementById('root')!).render(
  <React.StrictMode>
    <Suspense fallback={null}>
      <RootView />
    </Suspense>
  </React.StrictMode>,
);
