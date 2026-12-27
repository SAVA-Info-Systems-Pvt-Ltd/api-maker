
export type Json = string | number | boolean | null | { [key: string]: Json | undefined } | Json[]

export type Database = {
  
  "callables": {
          Tables: {
            "authors": {
                  Row: {
                    "id": number,"name": string,"post_id": number | null,"post_of": {
              "base": (string)[] | null,
"extra": NonNullable<Json>,
"how_long": string | null,
"id": number,
"many": (unknown)[] | null,
"moods": (Database["callables"]['Enums']["mood"])[] | null,
"one": string | null,
"other": Database["callables_other"]['Enums']["hidden_mood"] | null,
"pairs": Database["callables"]['CompositeTypes']["pair"] | null,
"slug": string | null,
"title": string
            } | null,"takes_row": number | null
                  }
                  ComputedFields: "post_of" | "takes_row"
                  Insert: {
                    "id": number,"name": string,"post_id"?: number | null
                  }
                  Update: {
                    "id"?: number,"name"?: string,"post_id"?: number | null
                  }
                  Relationships: [
                    {
      foreignKeyName: "authors_post_id_fkey"
      columns: ["post_id"]
isOneToOne: false
      referencedRelation: "posts"
      referencedColumns: ["id"]
    },{
      foreignKeyName: "authors_post_id_fkey"
      columns: ["post_id"]
isOneToOne: false
      referencedRelation: "v_insert"
      referencedColumns: ["id"]
    },{
      foreignKeyName: "authors_post_id_fkey"
      columns: ["post_id"]
isOneToOne: false
      referencedRelation: "v_plain"
      referencedColumns: ["id"]
    },{
      foreignKeyName: "authors_post_id_fkey"
      columns: ["post_id"]
isOneToOne: false
      referencedRelation: "v_update"
      referencedColumns: ["id"]
    }
                  ]
                },"posts": {
                  Row: {
                    "base": (string)[] | null,"extra": NonNullable<Json>,"how_long": string | null,"id": number,"many": (unknown)[] | null,"moods": (Database["callables"]['Enums']["mood"])[] | null,"one": string | null,"other": Database["callables_other"]['Enums']["hidden_mood"] | null,"pairs": Database["callables"]['CompositeTypes']["pair"] | null,"slug": string | null,"title": string,"as_json": Json | null,"authors_of": {
              "id": number,
"name": string,
"post_id": number | null
            } | null,"excerpt": string | null,"first_author": {
              "id": number,
"name": string,
"post_id": number | null
            } | null
                  }
                  ComputedFields: "as_json" | "authors_of" | "excerpt" | "first_author"
                  Insert: {
                    "base"?: (string)[] | null,"extra"?: NonNullable<Json>,"how_long"?: string | null,"id"?: never,"many"?: (unknown)[] | null,"moods"?: (Database["callables"]['Enums']["mood"])[] | null,"one"?: string | null,"other"?: Database["callables_other"]['Enums']["hidden_mood"] | null,"pairs"?: Database["callables"]['CompositeTypes']["pair"] | null,"slug"?: never,"title": string
                  }
                  Update: {
                    "base"?: (string)[] | null,"extra"?: NonNullable<Json>,"how_long"?: string | null,"id"?: never,"many"?: (unknown)[] | null,"moods"?: (Database["callables"]['Enums']["mood"])[] | null,"one"?: string | null,"other"?: Database["callables_other"]['Enums']["hidden_mood"] | null,"pairs"?: Database["callables"]['CompositeTypes']["pair"] | null,"slug"?: never,"title"?: string
                  }
                  Relationships: [
                    
                  ]
                }
          }
          Views: {
            "v_insert": {
                  Row: {
                    "id": number,"n": number | null,"title": string
                  }
                  ComputedFields: never
                  Insert: {
                           "id"?: number | null,"n"?: number | null,"title"?: string | null
                         }
                        Relationships: [
                    
                  ]
                },"v_never": {
                  Row: {
                    "n": number | null
                  }
                  ComputedFields: never
                  Relationships: [
                    
                  ]
                },"v_plain": {
                  Row: {
                    "id": number,"loud": string | null,"title": string
                  }
                  ComputedFields: never
                  Insert: {
                           "id"?: number | null,"loud"?: never,"title"?: string | null
                         }
                        Update: {
                           "id"?: number | null,"loud"?: never,"title"?: string | null
                         }
                        Relationships: [
                    
                  ]
                },"v_rule": {
                  Row: {
                    "n": number | null,"title": string
                  }
                  ComputedFields: never
                  Insert: {
                           "n"?: number | null,"title"?: string | null
                         }
                        Relationships: [
                    
                  ]
                },"v_update": {
                  Row: {
                    "id": number,"n": number | null,"title": string
                  }
                  ComputedFields: never
                  Update: {
                           "id"?: number | null,"n"?: number | null,"title"?: string | null
                         }
                        Relationships: [
                    
                  ]
                }
          }
          Functions: {
            "as_json":
{ Args: { "p": Omit<Database["callables"]['Tables']["posts"]['Row'], Database["callables"]['Tables']["posts"]['ComputedFields']> }; Returns: Json
                           },
"authors_of":
{ Args: { "p": Omit<Database["callables"]['Tables']["posts"]['Row'], Database["callables"]['Tables']["posts"]['ComputedFields']> }; Returns: {
              "id": number,
"name": string,
"post_id": number | null
            }[]
                          SetofOptions: {
        from: "callables.posts"
        to: "authors"
        isOneToOne: false
        isSetofReturn: true
      } },
"excerpt":
{ Args: { "": Database["callables"]['Tables']["posts"]['Row'] }; Returns: { error: true } & "the function callables.excerpt with parameter or with a single unnamed json/jsonb parameter, but no matches were found in the schema cache"
                           },
"first_author":
{ Args: { "p": Omit<Database["callables"]['Tables']["posts"]['Row'], Database["callables"]['Tables']["posts"]['ComputedFields']> }; Returns: {
              "id": number,
"name": string,
"post_id": number | null
            }
                          SetofOptions: {
        from: "callables.posts"
        to: "authors"
        isOneToOne: true
        isSetofReturn: true
      } },
"gives_anything":
{ Args: { "a": unknown }; Returns: unknown
                           },
"gives_other":
{ Args: Record<PropertyKey, never>; Returns: Database["callables_other"]['Tables']["things"]['Row'][]
                          SetofOptions: {
        from: "*"
        to: "things"
        isOneToOne: false
        isSetofReturn: true
      } },
"gives_out":
{ Args: Record<PropertyKey, never>; Returns: number
                           },
"gives_outs":
{ Args: Record<PropertyKey, never>; Returns: Record<string, unknown>
                           },
"gives_pair":
{ Args: Record<PropertyKey, never>; Returns: Database["callables"]['CompositeTypes']["pair"]
                          SetofOptions: {
        from: "*"
        to: "pair"
        isOneToOne: true
        isSetofReturn: false
      } },
"gives_pairs":
{ Args: Record<PropertyKey, never>; Returns: Database["callables"]['CompositeTypes']["pair"][]
                          SetofOptions: {
        from: "*"
        to: "pair"
        isOneToOne: false
        isSetofReturn: true
      } },
"gives_record":
{ Args: Record<PropertyKey, never>; Returns: Record<string, unknown>
                           },
"gives_records":
{ Args: Record<PropertyKey, never>; Returns: Record<string, unknown>[]
                           },
"gives_set":
{ Args: Record<PropertyKey, never>; Returns: string[]
                           },
"gives_table":
{ Args: Record<PropertyKey, never>; Returns: {
              "a": string,"m": Database["callables"]['Enums']["mood"],"z": unknown
            }[]
                           },
"gives_void":
{ Args: Record<PropertyKey, never>; Returns: undefined
                           },
"half_named":
{ Args: { ""?: string,"a": number }; Returns: number
                           },
"kinds":
{ Args: { "i": string,"m": Database["callables"]['Enums']["mood"],"many": (unknown)[],"one": unknown,"p": Database["callables"]['CompositeTypes']["pair"],"r": Omit<Database["callables"]['Tables']["posts"]['Row'], Database["callables"]['Tables']["posts"]['ComputedFields']>,"rs": (Database["callables"]['Tables']["posts"]['Row'])[],"v": (string)[] }; Returns: unknown
                           },
"maybe":
{ Args: Record<PropertyKey, never>; Returns: { error: true } & "Could not choose the best candidate function between: callables.maybe(), callables.maybe( => int8). Try renaming the parameters or the function itself in the database so function overloading can be resolved"
                           } |
{ Args: { ""?: string }; Returns: number
                           },
"post_of":
{ Args: { "a": Omit<Database["callables"]['Tables']["authors"]['Row'], Database["callables"]['Tables']["authors"]['ComputedFields']> }; Returns: {
              "base": (string)[] | null,
"extra": NonNullable<Json>,
"how_long": string | null,
"id": number,
"many": (unknown)[] | null,
"moods": (Database["callables"]['Enums']["mood"])[] | null,
"one": string | null,
"other": Database["callables_other"]['Enums']["hidden_mood"] | null,
"pairs": Database["callables"]['CompositeTypes']["pair"] | null,
"slug": string | null,
"title": string
            }
                          SetofOptions: {
        from: "callables.authors"
        to: "posts"
        isOneToOne: true
        isSetofReturn: false
      } },
"takes_json":
{ Args: { "": Json }; Returns: number
                           },
"takes_row":
{ Args: { "": Database["callables"]['Tables']["authors"]['Row'] }; Returns: { error: true } & "the function callables.takes_row with parameter or with a single unnamed json/jsonb parameter, but no matches were found in the schema cache"
                           },
"takes_text":
{ Args: { "": string }; Returns: number
                           },
"takes_text_or_nothing":
{ Args: { ""?: string }; Returns: number
                           },
"title":
{ Args: { "p": Omit<Database["callables"]['Tables']["posts"]['Row'], Database["callables"]['Tables']["posts"]['ComputedFields']> }; Returns: string
                           },
"ways":
{ Args: { "a": number }; Returns: string
                           } |
{ Args: { "a": number,"b": string,"c": string }; Returns: string
                           } |
{ Args: { "b": string,"z": number }; Returns: number
                           },
"which":
{ Args: { "id": number }; Returns: { error: true } & "Could not choose the best candidate function between: callables.which(id => int4), callables.which(id => text), callables.which(id => uuid). Try renaming the parameters or the function itself in the database so function overloading can be resolved"
                           } |
{ Args: { "id": string }; Returns: { error: true } & "Could not choose the best candidate function between: callables.which(id => int4), callables.which(id => text), callables.which(id => uuid). Try renaming the parameters or the function itself in the database so function overloading can be resolved"
                           } |
{ Args: { "id": string }; Returns: { error: true } & "Could not choose the best candidate function between: callables.which(id => int4), callables.which(id => text), callables.which(id => uuid). Try renaming the parameters or the function itself in the database so function overloading can be resolved"
                           }
          }
          Enums: {
            "mood": "good"|"bad"
          }
          CompositeTypes: {
            "pair": {
                        "a": number | null,"b": unknown,"c": (string)[] | null,"d": Json | null
                      }
          }
        },"callables_other": {
          Tables: {
            "things": {
                  Row: {
                    "id": number,"note": string | null
                  }
                  ComputedFields: never
                  Insert: {
                    "id": number,"note"?: string | null
                  }
                  Update: {
                    "id"?: number,"note"?: string | null
                  }
                  Relationships: [
                    
                  ]
                }
          }
          Views: {
            [_ in never]: never
          }
          Functions: {
            [_ in never]: never
          }
          Enums: {
            "hidden_mood": "up"|"down"
          }
          CompositeTypes: {
            [_ in never]: never
          }
        }
}

type DatabaseWithoutInternals = Omit<Database, '__InternalSupabase'>

type DefaultSchema = DatabaseWithoutInternals[Extract<keyof Database, "callables">]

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
  "callables": {
          Enums: {
            "mood": ["good", "bad"]
          }
        },"callables_other": {
          Enums: {
            "hidden_mood": ["up", "down"]
          }
        }
} as const
