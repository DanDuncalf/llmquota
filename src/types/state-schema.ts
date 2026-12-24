// =============================================================================
// State schema — runtime validation for data/state.json
// =============================================================================
// Lives beside quota.ts so a field added to the normalized shape is added to
// the schema in the same edit. Unknown keys are stripped by default, so a
// schema that lags silently drops new fields on every API read.
// =============================================================================

import { z } from 'zod';

// Provider ids are validated against the card registry, not a hardcoded enum:
// cards are data (config/cards/*.json), so the enum would be a second source of
// truth that drifts every time a card is added.
const ProviderId = z.string().min(1).max(64);

const ResetCreditSchema = z.object({
  id: z.string(),
  title: z.string().optional(),
  description: z.string().optional(),
  status: z.string().optional(),
  reset_type: z.string().optional(),
  granted_at: z.string().optional(),
  expires_at: z.string().optional(),
});

const RenewalSchema = z.object({
  at: z.string(),
  cycle: z.string().optional(),
  auto_renew: z.boolean().optional(),
  plan: z.string().optional(),
  source: z.enum(['provider_api', 'derived']).optional(),
  note: z.string().optional(),
});

const BucketSchema = z.object({
  model_id: z.string(),
  provider: ProviderId,
  account: z.string().optional(),
  display_name: z.string().optional(),
  window_label: z.string().optional(),
  tier_type: z.enum(['rolling_window', 'periodic_fixed', 'metered']),
  capacity: z.object({
    used_pct: z.number().min(0).max(100),
    reset_in_seconds: z.number().min(0),
    limit_window_hours: z.number().optional(),
    resets_at: z.string().optional(),
    balance_usd: z.number().optional(),
    balance_credits: z.number().optional(),
    spend_usd: z.number().optional(),
    spend_period_label: z.string().optional(),
    limit_label: z.string().optional(),
    backup_enabled: z.boolean().optional(),
    balance_count: z.number().min(0).optional(),
    balance_unit_label: z.string().max(32).optional(),
    reset_unknown: z.boolean().optional(),
  }),
  waste_risk: z.enum(['CRITICAL', 'HIGH', 'MODERATE', 'LOW', 'NONE']),
  routing_priority: z.number(),
  waste_score: z.number().optional(),
  last_updated: z.string(),
  notes: z.string().optional(),
  reset_credits: z.array(ResetCreditSchema).optional(),
  renewal: RenewalSchema.optional(),
  unavailable: z.boolean().optional(),
  info_only: z.boolean().optional(),
  unavailable_reason: z.string().optional(),
});

const TokenTallySchema = z.object({
  input: z.number(),
  output: z.number(),
  cache_read: z.number(),
  cache_write: z.number(),
  total: z.number(),
  requests: z.number(),
});

const ModelUsageSchema = z.object({
  model: z.string(),
  display_name: z.string().optional(),
  windows: z.object({
    h1: TokenTallySchema,
    h5: TokenTallySchema,
    h24: TokenTallySchema,
  }),
  last_seen: z.string().optional(),
  in_catalog: z.boolean().optional(),
});

const ProviderModelsSchema = z.object({
  provider: ProviderId,
  account: z.string().optional(),
  catalog: z.array(z.string()),
  catalog_source: z.enum(['provider_api', 'local_config', 'observed', 'mixed', 'unavailable']),
  catalog_labels: z.record(z.string()).optional(),
  usage: z.array(ModelUsageSchema),
  usage_source: z.string(),
  last_activity: z.string().optional(),
  monthly: z
    .object({
      period: z.string(),
      total_tokens: z.number(),
      models: z.array(
        z.object({ model: z.string(), tokens: z.number(), cost_usd: z.number() }),
      ),
    })
    .optional(),
  note: z.string().optional(),
});

const UsagePulseModelSchema = z.object({
  model: z.string(),
  cached: z.array(z.number()),
  output: z.array(z.number()),
  uncached: z.array(z.number()),
});

const UsagePulseViewSchema = z.object({
  range_ms: z.number(),
  bucket_ms: z.number(),
  end_ms: z.number(),
  models: z.array(UsagePulseModelSchema),
});

const UsagePulseSchema = z.object({
  bucket_ms: z.number(),
  buckets: z.number(),
  providers: z.array(
    z.object({
      provider: ProviderId,
      account: z.string().optional(),
      end_ms: z.number(),
      last_activity_ms: z.number().optional(),
      models: z.array(UsagePulseModelSchema),
      views: z.array(UsagePulseViewSchema).optional(),
    }),
  ),
});


const StateSchema = z.object({
  schema_version: z.literal(1),
  generated_at: z.string(),
  source: z.enum(['mock', 'real']),
  buckets: z.array(BucketSchema),
  provider_models: z.array(ProviderModelsSchema).optional(),
  usage_pulse: UsagePulseSchema.optional(),
});

export { StateSchema };
