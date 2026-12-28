import { StrictMode } from 'react';
import { createRoot } from 'react-dom/client';
import App from './App';
import './index.css';
import { createMockService } from './service/mock';
import { createTauriService, isTauri } from './service/tauri';

// Inside the desktop app: the real engine. In a plain browser (development): the mock.
const service = isTauri() ? createTauriService() : createMockService();

createRoot(document.getElementById('root')!).render(
  <StrictMode>
    <App service={service} />
  </StrictMode>,
);
