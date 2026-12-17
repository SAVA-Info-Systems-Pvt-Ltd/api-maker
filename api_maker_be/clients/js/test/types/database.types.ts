// A `Database` as `supabase gen types typescript` writes it (the shape of Supabase CLI 3.6), for the check of the types.
export type Json = string | number | boolean | null | { [key: string]: Json | undefined } | Json[]

export type Database = {
    __InternalSupabase: { PostgrestVersion: '13.0.5' }
    public: {
        Tables: {
            notes: {
                Row: { id: number; text: string; tags: string[]; done: boolean; created_at: string }
                Insert: { id?: never; text: string; tags?: string[]; done?: boolean; created_at?: string }
                Update: { id?: never; text?: string; tags?: string[]; done?: boolean; created_at?: string }
                Relationships: []
            }
        }
        Views: {
            open_notes: { Row: { id: number | null; text: string | null }; Relationships: [] }
        }
        Functions: { [_ in never]: never }
        Enums: { [_ in never]: never }
        CompositeTypes: { [_ in never]: never }
    }
    reporting: {
        Tables: {
            totals: {
                Row: { day: string; count: number }
                Insert: { day: string; count: number }
                Update: { day?: string; count?: number }
                Relationships: []
            }
        }
        Views: { [_ in never]: never }
        Functions: { [_ in never]: never }
        Enums: { [_ in never]: never }
        CompositeTypes: { [_ in never]: never }
    }
}
