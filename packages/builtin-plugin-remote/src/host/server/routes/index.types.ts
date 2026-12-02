import type { CoreProfileItem, CoreTarget, CoreTaskEvent, CoreVersionItem } from '../../../shared/core'
import type { RemoteAuthMethod, RemoteConnectionState, RemoteProgress, RemoteTunnelMode } from '../../types/index'

export interface RemoteMachineListItem {
  id?: string
  name?: string
  host?: string
  port?: number
  user?: string
  hasPassword?: boolean
  hasPassphrase?: boolean
  remotePort?: number
  profileName?: string
  startCommand?: string
  color?: string
  tintBorder?: boolean
  state?: RemoteConnectionState
  tunnelBaseUrl?: string
  lastError?: string
  dshMissing?: boolean
  progress?: RemoteProgress
  nextRetryAt?: number
  authMethod?: RemoteAuthMethod
}

export interface RemoteSettingsBody {
  enabled?: boolean
}

export interface RemoteSettingsResponse {
  enabled?: boolean
  error?: string
}

export interface RemoteSessionRoleResponse {
  role?: string
  remote?: boolean
  origin?: string
  error?: string
}

export interface RemoteMachinesResponse {
  enabled?: boolean
  items?: RemoteMachineListItem[]
  discovered?: RemoteMachineListItem[]
  error?: string
}

interface RemoteMachineRowBody {
  name?: string
  host?: string
  port?: number
  user?: string
  remotePort?: number
  profileName?: string
  startCommand?: string
  color?: string
  tintBorder?: boolean
}

interface RemoteMachineSecretsBody {
  password?: string
  passphrase?: string
}

export interface RemoteMachineSaveBody {
  machineId?: string
  row?: RemoteMachineRowBody
  secrets?: RemoteMachineSecretsBody
}

export interface RemoteMachineIdBody {
  machineId?: string
}

export interface RemoteInstallRequestBody {
  machineId?: string
  reinstall?: boolean
}

export interface RemoteAccessTunnelBody {
  mode?: RemoteTunnelMode
  token?: string
  hostname?: string
}

export interface GetAccessQuery {
  sincePairingUseSeq?: number
}

export interface GetMachinesEventsQuery {
  machineId?: string
  sinceSeq?: number
}

export interface GetCoreCurrentQuery {
  machineId: string
}

export interface GetCoreProfilesQuery {
  machineId: string
}

export interface RemoteCoreCurrentResponse {
  item?: CoreTarget
  error?: string
}

export interface RemoteCoreProfilesResponse {
  items?: CoreProfileItem[]
  error?: string
}

export interface RemoteCoreVersionsResponse {
  items?: CoreVersionItem[]
  error?: string
}

interface RemoteMachineEventItem {
  seq?: number
  ts?: string
  machineId?: string
  stage?: string
  line?: string
  terminal?: string
  reason?: string
}

export interface RemoteMachineEventsResponse {
  items?: RemoteMachineEventItem[]
  nextSeq?: number
  error?: string
}

export interface RemoteTestResponse {
  ok?: boolean
  banner?: string
  message?: string
  error?: string
}

export interface RemoteConnectResponse {
  tunnelBaseUrl?: string
  error?: string
}

export interface RemoteInstallResponse {
  installed?: string[]
  dshRef?: string
  dshVersion?: string
  dshPath?: string
  credentialsCopied?: boolean
  credentialsError?: string
  error?: string
}

export interface RemoteActionResponse {
  error?: string
}

interface SyncPreviewPluginItem {
  name?: string
  spec?: string
  syncable?: boolean
  reason?: string
}

interface SyncPreviewSkillItem {
  name?: string
  root?: string
}

export interface SyncPreviewResponse {
  plugins?: SyncPreviewPluginItem[]
  skills?: SyncPreviewSkillItem[]
  error?: string
}

interface SyncPluginRefBody {
  name?: string
  spec?: string
}

interface SyncSkillRefBody {
  name?: string
  root?: string
}

export interface SyncApplyBody {
  machineId?: string
  plugins?: SyncPluginRefBody[]
  skills?: SyncSkillRefBody[]
}

interface SyncApplyItemResult {
  kind?: string
  name?: string
  root?: string
  ok?: boolean
  error?: string
  log?: string
}

export interface SyncApplyResponse {
  items?: SyncApplyItemResult[]
  error?: string
}

export interface RemoteCoreInstallBody {
  machineId?: string
  tag?: string
  force?: boolean
}

export interface RemoteCoreActivateBody {
  machineId?: string
  slotKey?: string
}

export interface RemoteCoreRemoveBody {
  machineId?: string
  slotKey?: string
}

export interface RemoteCoreTaskAcceptedResponse {
  taskId?: string
  error?: string
}

export interface GetCoreTasksEventsQuery {
  taskId?: string
  sinceSeq?: string | number
}

export interface RemoteCoreTaskEventsResponse {
  items?: CoreTaskEvent[]
  nextSeq?: number
  error?: string
}
