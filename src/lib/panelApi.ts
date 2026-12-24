import { invoke } from '@tauri-apps/api/core'
import type { PageTemplate, PanelConfig, WidgetSpec } from './panel'
import type { PreviewPayload } from './preview'

export const getPanel = () => invoke<PanelConfig>('get_panel')
export const savePanel = (panel: PanelConfig) => invoke<void>('save_panel', { panel })
export const widgetCatalog = () => invoke<WidgetSpec[]>('widget_catalog')
export const panelTemplates = () => invoke<PageTemplate[]>('panel_templates')
export const previewData = () => invoke<PreviewPayload>('preview_data')
