import { invoke } from '@tauri-apps/api/core'
import type { PageConfig } from './deck'
import type { PageTemplate, PanelConfig, WidgetSpec } from './panel'
import type { PreviewPayload } from './preview'
import type { Screen } from './screen'

export const getPanel = () => invoke<PanelConfig>('get_panel')
/** Stores what changed, or nothing when a part is not valid; answers with what is stored. */
export const saveScreen = ({ panel, deck }: Screen) =>
  invoke<Screen>('save_screen', { panel, deck })
export const widgetCatalog = () => invoke<WidgetSpec[]>('widget_catalog')
export const panelTemplates = () => invoke<PageTemplate[]>('panel_templates')
/** The button sets that some page templates show. */
export const templateButtonSets = () => invoke<PageConfig[]>('template_button_sets')
export const previewData = () => invoke<PreviewPayload>('preview_data')
