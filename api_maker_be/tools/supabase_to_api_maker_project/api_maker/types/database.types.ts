
export type Json = string | number | boolean | null | { [key: string]: Json | undefined } | Json[]

export type Database = {
  
  "pgmq_public": {
          Tables: {
            [_ in never]: never
          }
          Views: {
            [_ in never]: never
          }
          Functions: {
            "archive":
{ Args: { "message_id": number,"queue_name": string }; Returns: boolean
                           },
"delete":
{ Args: { "message_id": number,"queue_name": string }; Returns: boolean
                           },
"pop":
{ Args: { "queue_name": string }; Returns: unknown[]
                          SetofOptions: {
        from: "*"
        to: "message_record"
        isOneToOne: false
        isSetofReturn: true
      } },
"read":
{ Args: { "n": number,"queue_name": string,"sleep_seconds": number }; Returns: unknown[]
                          SetofOptions: {
        from: "*"
        to: "message_record"
        isOneToOne: false
        isSetofReturn: true
      } },
"send":
{ Args: { "message": Json,"queue_name": string,"sleep_seconds"?: number }; Returns: number[]
                           },
"send_batch":
{ Args: { "messages": (Json)[],"queue_name": string,"sleep_seconds"?: number }; Returns: number[]
                           }
          }
          Enums: {
            [_ in never]: never
          }
          CompositeTypes: {
            [_ in never]: never
          }
        },"public": {
          Tables: {
            "activity": {
                  Row: {
                    "actor_id": string | null,"created_at": string,"details": NonNullable<Json>,"id": number,"kind": string,"team_id": string | null
                  }
                  ComputedFields: never
                  Insert: {
                    "actor_id"?: string | null,"created_at"?: string,"details"?: NonNullable<Json>,"id"?: never,"kind": string,"team_id"?: string | null
                  }
                  Update: {
                    "actor_id"?: string | null,"created_at"?: string,"details"?: NonNullable<Json>,"id"?: never,"kind"?: string,"team_id"?: string | null
                  }
                  Relationships: [
                    
                  ]
                },"comments": {
                  Row: {
                    "author_id": string,"body": string,"created_at": string,"id": number,"task_id": number
                  }
                  ComputedFields: never
                  Insert: {
                    "author_id"?: string,"body": string,"created_at"?: string,"id"?: never,"task_id": number
                  }
                  Update: {
                    "author_id"?: string,"body"?: string,"created_at"?: string,"id"?: never,"task_id"?: number
                  }
                  Relationships: [
                    {
      foreignKeyName: "comments_author_id_fkey"
      columns: ["author_id"]
isOneToOne: false
      referencedRelation: "profiles"
      referencedColumns: ["id"]
    },{
      foreignKeyName: "comments_task_id_fkey"
      columns: ["task_id"]
isOneToOne: false
      referencedRelation: "task_overview"
      referencedColumns: ["id"]
    },{
      foreignKeyName: "comments_task_id_fkey"
      columns: ["task_id"]
isOneToOne: false
      referencedRelation: "tasks"
      referencedColumns: ["id"]
    }
                  ]
                },"cron_heartbeat": {
                  Row: {
                    "beat_at": string,"id": number
                  }
                  ComputedFields: never
                  Insert: {
                    "beat_at"?: string,"id"?: never
                  }
                  Update: {
                    "beat_at"?: string,"id"?: never
                  }
                  Relationships: [
                    
                  ]
                },"feedback": {
                  Row: {
                    "author": string,"body": string,"created_at": string,"id": number
                  }
                  ComputedFields: never
                  Insert: {
                    "author"?: string,"body": string,"created_at"?: string,"id"?: never
                  }
                  Update: {
                    "author"?: string,"body"?: string,"created_at"?: string,"id"?: never
                  }
                  Relationships: [
                    
                  ]
                },"labels": {
                  Row: {
                    "color": string,"id": number,"name": string
                  }
                  ComputedFields: never
                  Insert: {
                    "color": string,"id"?: never,"name": string
                  }
                  Update: {
                    "color"?: string,"id"?: never,"name"?: string
                  }
                  Relationships: [
                    
                  ]
                },"plans": {
                  Row: {
                    "id": string,"name": string,"price_cents": number,"recommended": boolean,"seats": number
                  }
                  ComputedFields: never
                  Insert: {
                    "id": string,"name": string,"price_cents": number,"recommended"?: boolean,"seats": number
                  }
                  Update: {
                    "id"?: string,"name"?: string,"price_cents"?: number,"recommended"?: boolean,"seats"?: number
                  }
                  Relationships: [
                    
                  ]
                },"profiles": {
                  Row: {
                    "avatar_url": string | null,"created_at": string,"full_name": string | null,"id": string,"role": string,"updated_at": string,"username": string | null
                  }
                  ComputedFields: never
                  Insert: {
                    "avatar_url"?: string | null,"created_at"?: string,"full_name"?: string | null,"id": string,"role"?: string,"updated_at"?: string,"username"?: string | null
                  }
                  Update: {
                    "avatar_url"?: string | null,"created_at"?: string,"full_name"?: string | null,"id"?: string,"role"?: string,"updated_at"?: string,"username"?: string | null
                  }
                  Relationships: [
                    
                  ]
                },"projects": {
                  Row: {
                    "archived": boolean,"created_at": string,"id": number,"name": string,"team_id": string
                  }
                  ComputedFields: never
                  Insert: {
                    "archived"?: boolean,"created_at"?: string,"id"?: never,"name": string,"team_id": string
                  }
                  Update: {
                    "archived"?: boolean,"created_at"?: string,"id"?: never,"name"?: string,"team_id"?: string
                  }
                  Relationships: [
                    {
      foreignKeyName: "projects_team_id_fkey"
      columns: ["team_id"]
isOneToOne: false
      referencedRelation: "teams"
      referencedColumns: ["id"]
    }
                  ]
                },"public_posts": {
                  Row: {
                    "body": string,"created_at": string,"id": number,"published": boolean,"title": string
                  }
                  ComputedFields: never
                  Insert: {
                    "body": string,"created_at"?: string,"id"?: never,"published"?: boolean,"title": string
                  }
                  Update: {
                    "body"?: string,"created_at"?: string,"id"?: never,"published"?: boolean,"title"?: string
                  }
                  Relationships: [
                    
                  ]
                },"sms_outbox": {
                  Row: {
                    "code": string,"id": number,"phone": string,"sent_at": string
                  }
                  ComputedFields: never
                  Insert: {
                    "code": string,"id"?: never,"phone": string,"sent_at"?: string
                  }
                  Update: {
                    "code"?: string,"id"?: never,"phone"?: string,"sent_at"?: string
                  }
                  Relationships: [
                    
                  ]
                },"task_labels": {
                  Row: {
                    "label_id": number,"task_id": number
                  }
                  ComputedFields: never
                  Insert: {
                    "label_id": number,"task_id": number
                  }
                  Update: {
                    "label_id"?: number,"task_id"?: number
                  }
                  Relationships: [
                    {
      foreignKeyName: "task_labels_label_id_fkey"
      columns: ["label_id"]
isOneToOne: false
      referencedRelation: "labels"
      referencedColumns: ["id"]
    },{
      foreignKeyName: "task_labels_task_id_fkey"
      columns: ["task_id"]
isOneToOne: false
      referencedRelation: "task_overview"
      referencedColumns: ["id"]
    },{
      foreignKeyName: "task_labels_task_id_fkey"
      columns: ["task_id"]
isOneToOne: false
      referencedRelation: "tasks"
      referencedColumns: ["id"]
    }
                  ]
                },"tasks": {
                  Row: {
                    "archived": boolean,"assignee_id": string | null,"created_at": string,"created_by": string,"description": string | null,"due_on": string | null,"estimate": unknown,"id": number,"metadata": NonNullable<Json>,"priority": number,"project_id": number,"search": unknown,"status": Database["public"]['Enums']["task_status"],"tags": (string)[],"team_id": string,"title": string,"updated_at": string
                  }
                  ComputedFields: never
                  Insert: {
                    "archived"?: boolean,"assignee_id"?: string | null,"created_at"?: string,"created_by"?: string,"description"?: string | null,"due_on"?: string | null,"estimate"?: unknown,"id"?: never,"metadata"?: NonNullable<Json>,"priority"?: number,"project_id": number,"search"?: never,"status"?: Database["public"]['Enums']["task_status"],"tags"?: (string)[],"team_id": string,"title": string,"updated_at"?: string
                  }
                  Update: {
                    "archived"?: boolean,"assignee_id"?: string | null,"created_at"?: string,"created_by"?: string,"description"?: string | null,"due_on"?: string | null,"estimate"?: unknown,"id"?: never,"metadata"?: NonNullable<Json>,"priority"?: number,"project_id"?: number,"search"?: never,"status"?: Database["public"]['Enums']["task_status"],"tags"?: (string)[],"team_id"?: string,"title"?: string,"updated_at"?: string
                  }
                  Relationships: [
                    {
      foreignKeyName: "tasks_assignee_id_fkey"
      columns: ["assignee_id"]
isOneToOne: false
      referencedRelation: "profiles"
      referencedColumns: ["id"]
    },{
      foreignKeyName: "tasks_created_by_fkey"
      columns: ["created_by"]
isOneToOne: false
      referencedRelation: "profiles"
      referencedColumns: ["id"]
    },{
      foreignKeyName: "tasks_project_id_fkey"
      columns: ["project_id"]
isOneToOne: false
      referencedRelation: "projects"
      referencedColumns: ["id"]
    },{
      foreignKeyName: "tasks_team_id_fkey"
      columns: ["team_id"]
isOneToOne: false
      referencedRelation: "teams"
      referencedColumns: ["id"]
    }
                  ]
                },"team_members": {
                  Row: {
                    "joined_at": string,"role": Database["public"]['Enums']["team_role"],"team_id": string,"user_id": string
                  }
                  ComputedFields: never
                  Insert: {
                    "joined_at"?: string,"role"?: Database["public"]['Enums']["team_role"],"team_id": string,"user_id": string
                  }
                  Update: {
                    "joined_at"?: string,"role"?: Database["public"]['Enums']["team_role"],"team_id"?: string,"user_id"?: string
                  }
                  Relationships: [
                    {
      foreignKeyName: "team_members_team_id_fkey"
      columns: ["team_id"]
isOneToOne: false
      referencedRelation: "teams"
      referencedColumns: ["id"]
    },{
      foreignKeyName: "team_members_user_id_fkey"
      columns: ["user_id"]
isOneToOne: false
      referencedRelation: "profiles"
      referencedColumns: ["id"]
    }
                  ]
                },"teams": {
                  Row: {
                    "created_at": string,"created_by": string,"id": string,"name": string,"slug": string
                  }
                  ComputedFields: never
                  Insert: {
                    "created_at"?: string,"created_by"?: string,"id"?: string,"name": string,"slug": string
                  }
                  Update: {
                    "created_at"?: string,"created_by"?: string,"id"?: string,"name"?: string,"slug"?: string
                  }
                  Relationships: [
                    {
      foreignKeyName: "teams_created_by_fkey"
      columns: ["created_by"]
isOneToOne: false
      referencedRelation: "profiles"
      referencedColumns: ["id"]
    }
                  ]
                }
          }
          Views: {
            "task_overview": {
                  Row: {
                    "id": number,"priority": number,"project_name": string,"status": Database["public"]['Enums']["task_status"],"team_id": string,"title": string
                  }
                  ComputedFields: never
                  Relationships: [
                    {
      foreignKeyName: "tasks_team_id_fkey"
      columns: ["team_id"]
isOneToOne: false
      referencedRelation: "teams"
      referencedColumns: ["id"]
    }
                  ]
                }
          }
          Functions: {
            "add_numbers":
{ Args: { "a": number,"b"?: number }; Returns: number
                           },
"announce_to_team":
{ Args: { "p_team": string,"p_text": string }; Returns: undefined
                           },
"create_team":
{ Args: { "team_name": string }; Returns: string
                           },
"custom_access_token_hook":
{ Args: { "event": Json }; Returns: Json
                           },
"fail_on_purpose":
{ Args: Record<PropertyKey, never>; Returns: undefined
                           },
"is_admin":
{ Args: Record<PropertyKey, never>; Returns: boolean
                           },
"is_team_member":
{ Args: { "p_team": string }; Returns: boolean
                           },
"keep_sms":
{ Args: { "event": Json }; Returns: Json
                           },
"project_setup":
{ Args: Record<PropertyKey, never>; Returns: Json
                           },
"reset_sample_data":
{ Args: Record<PropertyKey, never>; Returns: undefined
                           },
"sample_secret_length":
{ Args: Record<PropertyKey, never>; Returns: number
                           },
"search_tasks":
{ Args: { "query": string }; Returns: {
              "archived": boolean,
"assignee_id": string | null,
"created_at": string,
"created_by": string,
"description": string | null,
"due_on": string | null,
"estimate": unknown,
"id": number,
"metadata": NonNullable<Json>,
"priority": number,
"project_id": number,
"search": unknown,
"status": Database["public"]['Enums']["task_status"],
"tags": (string)[],
"team_id": string,
"title": string,
"updated_at": string
            }[]
                          SetofOptions: {
        from: "*"
        to: "tasks"
        isOneToOne: false
        isSetofReturn: true
      } },
"seed_reference_data":
{ Args: Record<PropertyKey, never>; Returns: undefined
                           },
"task_stats":
{ Args: { "p_team": string }; Returns: Json
                           },
"team_role_of":
{ Args: { "p_team": string }; Returns: Database["public"]['Enums']["team_role"]
                           },
"uuid_or_null":
{ Args: { "value": string }; Returns: string
                           }
          }
          Enums: {
            "task_status": "todo"|"doing"|"done","team_role": "owner"|"admin"|"member"
          }
          CompositeTypes: {
            [_ in never]: never
          }
        },"reporting": {
          Tables: {
            [_ in never]: never
          }
          Views: {
            "team_stats": {
                  Row: {
                    "done_count": number,"task_count": number,"team_id": string
                  }
                  ComputedFields: never
                  Relationships: [
                    
                  ]
                }
          }
          Functions: {
            [_ in never]: never
          }
          Enums: {
            [_ in never]: never
          }
          CompositeTypes: {
            [_ in never]: never
          }
        }
}

type DatabaseWithoutInternals = Omit<Database, '__InternalSupabase'>

type DefaultSchema = DatabaseWithoutInternals[Extract<keyof Database, "public">]

export type Tables<
  DefaultSchemaTableNameOrOptions extends
    | keyof (DefaultSchema["Tables"] & DefaultSchema["Views"])
    | { schema: keyof DatabaseWithoutInternals },
  TableName extends DefaultSchemaTableNameOrOptions extends {
    schema: keyof DatabaseWithoutInternals
  }
    ? keyof (DatabaseWithoutInternals[DefaultSchemaTableNameOrOptions["schema"]]["Tables"] &
        DatabaseWithoutInternals[DefaultSchemaTableNameOrOptions["schema"]]["Views"])
    : never = never
> = DefaultSchemaTableNameOrOptions extends { schema: keyof DatabaseWithoutInternals }
  ? (DatabaseWithoutInternals[DefaultSchemaTableNameOrOptions["schema"]]["Tables"] &
      DatabaseWithoutInternals[DefaultSchemaTableNameOrOptions["schema"]]["Views"])[TableName] extends {
      Row: infer R
    }
    ? R
    : never
  : DefaultSchemaTableNameOrOptions extends keyof (DefaultSchema["Tables"] & DefaultSchema["Views"])
  ? (DefaultSchema["Tables"] & DefaultSchema["Views"])[DefaultSchemaTableNameOrOptions] extends {
      Row: infer R
    }
    ? R
    : never
  : never

export type TablesInsert<
  DefaultSchemaTableNameOrOptions extends
    | keyof DefaultSchema["Tables"]
    | { schema: keyof DatabaseWithoutInternals },
  TableName extends DefaultSchemaTableNameOrOptions extends {
    schema: keyof DatabaseWithoutInternals
  }
    ? keyof DatabaseWithoutInternals[DefaultSchemaTableNameOrOptions["schema"]]["Tables"]
    : never = never
> = DefaultSchemaTableNameOrOptions extends { schema: keyof DatabaseWithoutInternals }
  ? DatabaseWithoutInternals[DefaultSchemaTableNameOrOptions["schema"]]["Tables"][TableName] extends {
      Insert: infer I
    }
    ? I
    : never
  : DefaultSchemaTableNameOrOptions extends keyof DefaultSchema["Tables"]
  ? DefaultSchema["Tables"][DefaultSchemaTableNameOrOptions] extends {
      Insert: infer I
    }
    ? I
    : never
  : never

export type TablesUpdate<
  DefaultSchemaTableNameOrOptions extends
    | keyof DefaultSchema["Tables"]
    | { schema: keyof DatabaseWithoutInternals },
  TableName extends DefaultSchemaTableNameOrOptions extends {
    schema: keyof DatabaseWithoutInternals
  }
    ? keyof DatabaseWithoutInternals[DefaultSchemaTableNameOrOptions["schema"]]["Tables"]
    : never = never
> = DefaultSchemaTableNameOrOptions extends { schema: keyof DatabaseWithoutInternals }
  ? DatabaseWithoutInternals[DefaultSchemaTableNameOrOptions["schema"]]["Tables"][TableName] extends {
      Update: infer U
    }
    ? U
    : never
  : DefaultSchemaTableNameOrOptions extends keyof DefaultSchema["Tables"]
  ? DefaultSchema["Tables"][DefaultSchemaTableNameOrOptions] extends {
      Update: infer U
    }
    ? U
    : never
  : never

export type Enums<
  DefaultSchemaEnumNameOrOptions extends
    | keyof DefaultSchema["Enums"]
    | { schema: keyof DatabaseWithoutInternals },
  EnumName extends DefaultSchemaEnumNameOrOptions extends {
    schema: keyof DatabaseWithoutInternals
  }
    ? keyof DatabaseWithoutInternals[DefaultSchemaEnumNameOrOptions["schema"]]["Enums"]
    : never = never
> = DefaultSchemaEnumNameOrOptions extends { schema: keyof DatabaseWithoutInternals }
  ? DatabaseWithoutInternals[DefaultSchemaEnumNameOrOptions["schema"]]["Enums"][EnumName]
  : DefaultSchemaEnumNameOrOptions extends keyof DefaultSchema["Enums"]
  ? DefaultSchema["Enums"][DefaultSchemaEnumNameOrOptions]
  : never

export type CompositeTypes<
  PublicCompositeTypeNameOrOptions extends
    | keyof DefaultSchema["CompositeTypes"]
    | { schema: keyof DatabaseWithoutInternals },
  CompositeTypeName extends PublicCompositeTypeNameOrOptions extends {
    schema: keyof DatabaseWithoutInternals
  }
    ? keyof DatabaseWithoutInternals[PublicCompositeTypeNameOrOptions["schema"]]["CompositeTypes"]
    : never = never
> = PublicCompositeTypeNameOrOptions extends { schema: keyof DatabaseWithoutInternals }
  ? DatabaseWithoutInternals[PublicCompositeTypeNameOrOptions["schema"]]["CompositeTypes"][CompositeTypeName]
  : PublicCompositeTypeNameOrOptions extends keyof DefaultSchema["CompositeTypes"]
  ? DefaultSchema["CompositeTypes"][PublicCompositeTypeNameOrOptions]
  : never

export const Constants = {
  "pgmq_public": {
          Enums: {
            
          }
        },"public": {
          Enums: {
            "task_status": ["todo", "doing", "done"],"team_role": ["owner", "admin", "member"]
          }
        },"reporting": {
          Enums: {
            
          }
        }
} as const
