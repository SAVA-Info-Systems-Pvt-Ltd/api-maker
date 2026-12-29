// The typed calls of g : what each call of g.Sys takes and answers, the request and the answer, with the types of Go.
// Written from types.ts : do not edit.

package am

// ───────────────────────────────────────── what the calls take ─────────────────────────────────────────

// GetAll is what `getAll` and `getAllByStream` take : the table, and which of its rows.
//
//	am.GetAll{Instance: "mongodb", Database: "shop", Collection: "products"}
type GetAll struct {
	// Instance name.
	//
	// Required.
	Instance string
	// Database name.
	Database string
	// Table or collection name. On PostgreSQL with its schema : "public.orders".
	Collection string
	// Same as collection.
	Table string
	// If true, it will not throw cycle error.
	//
	// true = Default in custom APIs, schedulers, migration scripts, test cases, because they can not call themselves.
	//
	// false = Default in Events & pre hooks & post hooks.
	//
	// If utility class is called from default true category like custom API, it is true, otherwise false.
	NoCycle *bool
	// Default: true, If true, it will skip pre hook & post hook running.
	SkipHookRunning *bool
	// Headers of the call : x-am-response-case, x-am-cache-control...
	Headers any
	// The filter : a value per column, MongoDB operators ($gte, $in, $or...), dotted keys for related tables.
	Find any
	// Rows to leave out first.
	Skip int
	// At most this many rows.
	Limit int
	// "-last_update,first_name" (- for descending), or `{ last_update: -1 }`.
	Sort any
	// "first_name,last_name", "-password" (everything but), or `{ first_name: 1 }`.
	Select any
	// Replaces the ids of columns by the related rows : `[{ s_key: 'customer_id', t_col: 'customers' }]`.
	Deep any
	// true : the full response holds `totalCount`, the rows `find` matches before skip and limit.
	GetTotalCount bool
	// Other keys the API takes, which the struct has no field for.
	Other M
}

// JSON is the object of JSON which is sent : the fields of the GetAll which are set.
func (q GetAll) JSON() M {
	out := M{}
	if q.Instance != "" {
		out["instance"] = q.Instance
	}
	if q.Database != "" {
		out["database"] = q.Database
	}
	if q.Collection != "" {
		out["collection"] = q.Collection
	}
	if q.Table != "" {
		out["table"] = q.Table
	}
	if q.NoCycle != nil {
		out["noCycle"] = *q.NoCycle
	}
	if q.SkipHookRunning != nil {
		out["skipHookRunning"] = *q.SkipHookRunning
	}
	if q.Headers != nil {
		out["headers"] = q.Headers
	}
	under := M{}
	if q.Find != nil {
		under["find"] = q.Find
	}
	if q.Skip != 0 {
		under["skip"] = q.Skip
	}
	if q.Limit != 0 {
		under["limit"] = q.Limit
	}
	if q.Sort != nil {
		under["sort"] = q.Sort
	}
	if q.Select != nil {
		under["select"] = q.Select
	}
	if q.Deep != nil {
		under["deep"] = q.Deep
	}
	if q.GetTotalCount {
		under["getTotalCount"] = true
	}
	if len(under) > 0 {
		out["queryParams"] = under
	}
	for key, value := range q.Other {
		out[key] = value
	}
	return out
}

// MarshalJSON writes what is sent.
func (q GetAll) MarshalJSON() ([]byte, error) {
	return Marshal(q.JSON())
}

// GetById is what `getById` takes : the table, and the id of the row.
//
//	am.GetById{Instance: "mongodb", Database: "shop", Collection: "products", Id: 1}
type GetById struct {
	// Instance name.
	//
	// Required.
	Instance string
	// Database name.
	Database string
	// Table or collection name. On PostgreSQL with its schema : "public.orders".
	Collection string
	// Same as collection.
	Table string
	// If true, it will not throw cycle error.
	//
	// true = Default in custom APIs, schedulers, migration scripts, test cases, because they can not call themselves.
	//
	// false = Default in Events & pre hooks & post hooks.
	//
	// If utility class is called from default true category like custom API, it is true, otherwise false.
	NoCycle *bool
	// Default: true, If true, it will skip pre hook & post hook running.
	SkipHookRunning *bool
	// Headers of the call : x-am-response-case, x-am-cache-control...
	Headers any
	// Value of the primary key, or of the column `primaryKey`.
	//
	// Required.
	Id any
	// Another column to find the row by.
	PrimaryKey string
	// "first_name,last_name", "-password" (everything but), or `{ first_name: 1 }`.
	Select any
	// Replaces the ids of columns by the related rows : `[{ s_key: 'customer_id', t_col: 'customers' }]`.
	Deep any
	// Other keys the API takes, which the struct has no field for.
	Other M
}

// JSON is the object of JSON which is sent : the fields of the GetById which are set.
func (q GetById) JSON() M {
	out := M{}
	if q.Instance != "" {
		out["instance"] = q.Instance
	}
	if q.Database != "" {
		out["database"] = q.Database
	}
	if q.Collection != "" {
		out["collection"] = q.Collection
	}
	if q.Table != "" {
		out["table"] = q.Table
	}
	if q.NoCycle != nil {
		out["noCycle"] = *q.NoCycle
	}
	if q.SkipHookRunning != nil {
		out["skipHookRunning"] = *q.SkipHookRunning
	}
	if q.Headers != nil {
		out["headers"] = q.Headers
	}
	if q.Id != nil {
		out["id"] = q.Id
	}
	if q.PrimaryKey != "" {
		out["primaryKey"] = q.PrimaryKey
	}
	if q.Select != nil {
		out["select"] = q.Select
	}
	if q.Deep != nil {
		out["deep"] = q.Deep
	}
	for key, value := range q.Other {
		out[key] = value
	}
	return out
}

// MarshalJSON writes what is sent.
func (q GetById) MarshalJSON() ([]byte, error) {
	return Marshal(q.JSON())
}

// Save is what `saveSingleOrMultiple` and `masterSave` take : the table, and the row or the rows to save.
//
//	am.Save{Instance: "mongodb", Database: "shop", Collection: "products", SaveData: am.M{"name": "Pen"}}
type Save struct {
	// Instance name.
	//
	// Required.
	Instance string
	// Database name.
	Database string
	// Table or collection name. On PostgreSQL with its schema : "public.orders".
	Collection string
	// Same as collection.
	Table string
	// If true, it will not throw cycle error.
	//
	// true = Default in custom APIs, schedulers, migration scripts, test cases, because they can not call themselves.
	//
	// false = Default in Events & pre hooks & post hooks.
	//
	// If utility class is called from default true category like custom API, it is true, otherwise false.
	NoCycle *bool
	// Default: true, If true, it will skip pre hook & post hook running.
	SkipHookRunning *bool
	// Headers of the call : x-am-response-case, x-am-cache-control...
	Headers any
	// The row to save (an object), or the rows (an array).
	SaveData any
	// Default true, if true, it will allow update by id & replace by id & master save without version field and it
	// will not throw error when version is different.
	SkipConcurrencyControl *bool
	// Default true : the saved rows are returned. false : only `{ savedRowsCount }`, and the rows are not read back.
	ReturnData *bool
	// Other keys the API takes, which the struct has no field for.
	Other M
}

// JSON is the object of JSON which is sent : the fields of the Save which are set.
func (q Save) JSON() M {
	out := M{}
	if q.Instance != "" {
		out["instance"] = q.Instance
	}
	if q.Database != "" {
		out["database"] = q.Database
	}
	if q.Collection != "" {
		out["collection"] = q.Collection
	}
	if q.Table != "" {
		out["table"] = q.Table
	}
	if q.NoCycle != nil {
		out["noCycle"] = *q.NoCycle
	}
	if q.SkipHookRunning != nil {
		out["skipHookRunning"] = *q.SkipHookRunning
	}
	if q.Headers != nil {
		out["headers"] = q.Headers
	}
	if q.SaveData != nil {
		out["saveData"] = q.SaveData
	}
	if q.SkipConcurrencyControl != nil {
		out["skipConcurrencyControl"] = *q.SkipConcurrencyControl
	}
	if q.ReturnData != nil {
		out["returnData"] = *q.ReturnData
	}
	for key, value := range q.Other {
		out[key] = value
	}
	return out
}

// MarshalJSON writes what is sent.
func (q Save) MarshalJSON() ([]byte, error) {
	return Marshal(q.JSON())
}

// Query is what `query` and `queryByStream` take : the table, and which of its rows.
//
//	am.Query{Instance: "mongodb", Database: "shop", Collection: "products"}
type Query struct {
	// Instance name.
	//
	// Required.
	Instance string
	// Database name.
	Database string
	// Table or collection name. On PostgreSQL with its schema : "public.orders".
	Collection string
	// Same as collection.
	Table string
	// If true, it will not throw cycle error.
	//
	// true = Default in custom APIs, schedulers, migration scripts, test cases, because they can not call themselves.
	//
	// false = Default in Events & pre hooks & post hooks.
	//
	// If utility class is called from default true category like custom API, it is true, otherwise false.
	NoCycle *bool
	// Default: true, If true, it will skip pre hook & post hook running.
	SkipHookRunning *bool
	// Headers of the call : x-am-response-case, x-am-cache-control...
	Headers any
	// The filter : a value per column, MongoDB operators ($gte, $in, $or...), dotted keys for related tables.
	Find any
	// "-last_update,first_name" (- for descending), or `{ last_update: -1 }`.
	Sort any
	// Rows to leave out first.
	Skip int
	// At most this many rows.
	Limit int
	// "first_name,last_name", "-password" (everything but), or `{ first_name: 1 }`.
	Select any
	// Replaces the ids of columns by the related rows : `[{ s_key: 'customer_id', t_col: 'customers' }]`.
	Deep any
	// SQL databases : the columns the rows are grouped by.
	GroupBy any
	// true : the full response holds `totalCount`, the rows `find` matches before skip and limit.
	GetTotalCount bool
	// Other keys the API takes, which the struct has no field for.
	Other M
}

// JSON is the object of JSON which is sent : the fields of the Query which are set.
func (q Query) JSON() M {
	out := M{}
	if q.Instance != "" {
		out["instance"] = q.Instance
	}
	if q.Database != "" {
		out["database"] = q.Database
	}
	if q.Collection != "" {
		out["collection"] = q.Collection
	}
	if q.Table != "" {
		out["table"] = q.Table
	}
	if q.NoCycle != nil {
		out["noCycle"] = *q.NoCycle
	}
	if q.SkipHookRunning != nil {
		out["skipHookRunning"] = *q.SkipHookRunning
	}
	if q.Headers != nil {
		out["headers"] = q.Headers
	}
	if q.Find != nil {
		out["find"] = q.Find
	}
	if q.Sort != nil {
		out["sort"] = q.Sort
	}
	if q.Skip != 0 {
		out["skip"] = q.Skip
	}
	if q.Limit != 0 {
		out["limit"] = q.Limit
	}
	if q.Select != nil {
		out["select"] = q.Select
	}
	if q.Deep != nil {
		out["deep"] = q.Deep
	}
	if q.GroupBy != nil {
		out["groupBy"] = q.GroupBy
	}
	if q.GetTotalCount {
		out["getTotalCount"] = true
	}
	for key, value := range q.Other {
		out[key] = value
	}
	return out
}

// MarshalJSON writes what is sent.
func (q Query) MarshalJSON() ([]byte, error) {
	return Marshal(q.JSON())
}

// Count is what `count` takes : the table, and which of its rows are counted.
//
//	am.Count{Instance: "mongodb", Database: "shop", Collection: "products"}
type Count struct {
	// Instance name.
	//
	// Required.
	Instance string
	// Database name.
	Database string
	// Table or collection name. On PostgreSQL with its schema : "public.orders".
	Collection string
	// Same as collection.
	Table string
	// If true, it will not throw cycle error.
	//
	// true = Default in custom APIs, schedulers, migration scripts, test cases, because they can not call themselves.
	//
	// false = Default in Events & pre hooks & post hooks.
	//
	// If utility class is called from default true category like custom API, it is true, otherwise false.
	NoCycle *bool
	// Default: true, If true, it will skip pre hook & post hook running.
	SkipHookRunning *bool
	// Headers of the call : x-am-response-case, x-am-cache-control...
	Headers any
	// The rows to count. Without it, the whole table.
	Find any
	// Other keys the API takes, which the struct has no field for.
	Other M
}

// JSON is the object of JSON which is sent : the fields of the Count which are set.
func (q Count) JSON() M {
	out := M{}
	if q.Instance != "" {
		out["instance"] = q.Instance
	}
	if q.Database != "" {
		out["database"] = q.Database
	}
	if q.Collection != "" {
		out["collection"] = q.Collection
	}
	if q.Table != "" {
		out["table"] = q.Table
	}
	if q.NoCycle != nil {
		out["noCycle"] = *q.NoCycle
	}
	if q.SkipHookRunning != nil {
		out["skipHookRunning"] = *q.SkipHookRunning
	}
	if q.Headers != nil {
		out["headers"] = q.Headers
	}
	if q.Find != nil {
		out["find"] = q.Find
	}
	for key, value := range q.Other {
		out[key] = value
	}
	return out
}

// MarshalJSON writes what is sent.
func (q Count) MarshalJSON() ([]byte, error) {
	return Marshal(q.JSON())
}

// UpdateById is what `updateById` and `replaceById` take : the table, the id of the row and its new values.
//
//	am.UpdateById{Instance: "mongodb", Database: "shop", Collection: "products", Id: 1}
type UpdateById struct {
	// Instance name.
	//
	// Required.
	Instance string
	// Database name.
	Database string
	// Table or collection name. On PostgreSQL with its schema : "public.orders".
	Collection string
	// Same as collection.
	Table string
	// If true, it will not throw cycle error.
	//
	// true = Default in custom APIs, schedulers, migration scripts, test cases, because they can not call themselves.
	//
	// false = Default in Events & pre hooks & post hooks.
	//
	// If utility class is called from default true category like custom API, it is true, otherwise false.
	NoCycle *bool
	// Default: true, If true, it will skip pre hook & post hook running.
	SkipHookRunning *bool
	// Headers of the call : x-am-response-case, x-am-cache-control...
	Headers any
	// Value of the primary key, or of the column `primaryKey`.
	Id any
	// The columns to change (update by id), or the whole new row (replace by id).
	UpdateData any
	// Another column to find the row by.
	PrimaryKey string
	// true : inserts the row when there is none with this id.
	Upsert bool
	// 'before' : answer with the row as it was before the change. 'after' by default.
	ReturnDocument string
	// "first_name,last_name", "-password" (everything but), or `{ first_name: 1 }`.
	Select any
	// Replaces the ids of columns by the related rows : `[{ s_key: 'customer_id', t_col: 'customers' }]`.
	Deep any
	// System will throw when record not found for the operation
	ThrowErrorIfRecordNotFound bool
	// Default true, if true, it will allow update by id & replace by id & master save without version field and it
	// will not throw error when version is different.
	SkipConcurrencyControl *bool
	// Other keys the API takes, which the struct has no field for.
	Other M
}

// JSON is the object of JSON which is sent : the fields of the UpdateById which are set.
func (q UpdateById) JSON() M {
	out := M{}
	if q.Instance != "" {
		out["instance"] = q.Instance
	}
	if q.Database != "" {
		out["database"] = q.Database
	}
	if q.Collection != "" {
		out["collection"] = q.Collection
	}
	if q.Table != "" {
		out["table"] = q.Table
	}
	if q.NoCycle != nil {
		out["noCycle"] = *q.NoCycle
	}
	if q.SkipHookRunning != nil {
		out["skipHookRunning"] = *q.SkipHookRunning
	}
	if q.Headers != nil {
		out["headers"] = q.Headers
	}
	if q.Id != nil {
		out["id"] = q.Id
	}
	if q.UpdateData != nil {
		out["updateData"] = q.UpdateData
	}
	if q.PrimaryKey != "" {
		out["primaryKey"] = q.PrimaryKey
	}
	if q.Upsert {
		out["upsert"] = true
	}
	if q.ReturnDocument != "" {
		out["returnDocument"] = q.ReturnDocument
	}
	if q.Select != nil {
		out["select"] = q.Select
	}
	if q.Deep != nil {
		out["deep"] = q.Deep
	}
	if q.ThrowErrorIfRecordNotFound {
		out["throwErrorIfRecordNotFound"] = true
	}
	if q.SkipConcurrencyControl != nil {
		out["skipConcurrencyControl"] = *q.SkipConcurrencyControl
	}
	for key, value := range q.Other {
		out[key] = value
	}
	return out
}

// MarshalJSON writes what is sent.
func (q UpdateById) MarshalJSON() ([]byte, error) {
	return Marshal(q.JSON())
}

// UpdateMany is what `updateMany` takes : the table, which of its rows change, and their new values.
//
//	am.UpdateMany{Instance: "mongodb", Database: "shop", Collection: "products"}
type UpdateMany struct {
	// Instance name.
	//
	// Required.
	Instance string
	// Database name.
	Database string
	// Table or collection name. On PostgreSQL with its schema : "public.orders".
	Collection string
	// Same as collection.
	Table string
	// If true, it will not throw cycle error.
	//
	// true = Default in custom APIs, schedulers, migration scripts, test cases, because they can not call themselves.
	//
	// false = Default in Events & pre hooks & post hooks.
	//
	// If utility class is called from default true category like custom API, it is true, otherwise false.
	NoCycle *bool
	// Default: true, If true, it will skip pre hook & post hook running.
	SkipHookRunning *bool
	// Headers of the call : x-am-response-case, x-am-cache-control...
	Headers any
	// The rows to change. `{}` : every row.
	//
	// Required.
	Find any
	// The columns to change, with their new values.
	//
	// Required.
	UpdateData any
	// Default false. true : `updatedRows` is returned too, the rows `find` matched as they are after the update.
	ReturnData bool
	// Other keys the API takes, which the struct has no field for.
	Other M
}

// JSON is the object of JSON which is sent : the fields of the UpdateMany which are set.
func (q UpdateMany) JSON() M {
	out := M{}
	if q.Instance != "" {
		out["instance"] = q.Instance
	}
	if q.Database != "" {
		out["database"] = q.Database
	}
	if q.Collection != "" {
		out["collection"] = q.Collection
	}
	if q.Table != "" {
		out["table"] = q.Table
	}
	if q.NoCycle != nil {
		out["noCycle"] = *q.NoCycle
	}
	if q.SkipHookRunning != nil {
		out["skipHookRunning"] = *q.SkipHookRunning
	}
	if q.Headers != nil {
		out["headers"] = q.Headers
	}
	if q.Find != nil {
		out["find"] = q.Find
	}
	if q.UpdateData != nil {
		out["updateData"] = q.UpdateData
	}
	if q.ReturnData {
		out["returnData"] = true
	}
	for key, value := range q.Other {
		out[key] = value
	}
	return out
}

// MarshalJSON writes what is sent.
func (q UpdateMany) MarshalJSON() ([]byte, error) {
	return Marshal(q.JSON())
}

// Aggregate is what `aggregate` takes : the collection, and the stages of the pipeline.
//
//	am.Aggregate{Instance: "mongodb", Database: "shop", Collection: "products"}
type Aggregate struct {
	// Instance name.
	//
	// Required.
	Instance string
	// Database name.
	Database string
	// Table or collection name. On PostgreSQL with its schema : "public.orders".
	Collection string
	// Same as collection.
	Table string
	// If true, it will not throw cycle error.
	//
	// true = Default in custom APIs, schedulers, migration scripts, test cases, because they can not call themselves.
	//
	// false = Default in Events & pre hooks & post hooks.
	//
	// If utility class is called from default true category like custom API, it is true, otherwise false.
	NoCycle *bool
	// Default: true, If true, it will skip pre hook & post hook running.
	SkipHookRunning *bool
	// Headers of the call : x-am-response-case, x-am-cache-control...
	Headers any
	// The pipeline, an array of stages : `[{ $match: { ... } }, { $group: { ... } }]`.
	AggregateQuery []any
	// Other keys the API takes, which the struct has no field for.
	Other M
}

// JSON is the object of JSON which is sent : the fields of the Aggregate which are set.
func (q Aggregate) JSON() M {
	out := M{}
	if q.Instance != "" {
		out["instance"] = q.Instance
	}
	if q.Database != "" {
		out["database"] = q.Database
	}
	if q.Collection != "" {
		out["collection"] = q.Collection
	}
	if q.Table != "" {
		out["table"] = q.Table
	}
	if q.NoCycle != nil {
		out["noCycle"] = *q.NoCycle
	}
	if q.SkipHookRunning != nil {
		out["skipHookRunning"] = *q.SkipHookRunning
	}
	if q.Headers != nil {
		out["headers"] = q.Headers
	}
	if q.AggregateQuery != nil {
		out["aggregateQuery"] = q.AggregateQuery
	}
	for key, value := range q.Other {
		out[key] = value
	}
	return out
}

// MarshalJSON writes what is sent.
func (q Aggregate) MarshalJSON() ([]byte, error) {
	return Marshal(q.JSON())
}

// RemoveById is what `removeById` takes : the table, and the id of the row.
//
//	am.RemoveById{Instance: "mongodb", Database: "shop", Collection: "products", Id: 1}
type RemoveById struct {
	// Instance name.
	//
	// Required.
	Instance string
	// Database name.
	Database string
	// Table or collection name. On PostgreSQL with its schema : "public.orders".
	Collection string
	// Same as collection.
	Table string
	// If true, it will not throw cycle error.
	//
	// true = Default in custom APIs, schedulers, migration scripts, test cases, because they can not call themselves.
	//
	// false = Default in Events & pre hooks & post hooks.
	//
	// If utility class is called from default true category like custom API, it is true, otherwise false.
	NoCycle *bool
	// Default: true, If true, it will skip pre hook & post hook running.
	SkipHookRunning *bool
	// Headers of the call : x-am-response-case, x-am-cache-control...
	Headers any
	// Value of the primary key, or of the column `primaryKey`.
	Id any
	// Another column to find the row by.
	PrimaryKey string
	// "first_name,last_name", "-password" (everything but), or `{ first_name: 1 }`.
	Select any
	// Replaces the ids of columns by the related rows : `[{ s_key: 'customer_id', t_col: 'customers' }]`.
	Deep any
	// System will throw when record not found for the operation
	ThrowErrorIfRecordNotFound bool
	// Other keys the API takes, which the struct has no field for.
	Other M
}

// JSON is the object of JSON which is sent : the fields of the RemoveById which are set.
func (q RemoveById) JSON() M {
	out := M{}
	if q.Instance != "" {
		out["instance"] = q.Instance
	}
	if q.Database != "" {
		out["database"] = q.Database
	}
	if q.Collection != "" {
		out["collection"] = q.Collection
	}
	if q.Table != "" {
		out["table"] = q.Table
	}
	if q.NoCycle != nil {
		out["noCycle"] = *q.NoCycle
	}
	if q.SkipHookRunning != nil {
		out["skipHookRunning"] = *q.SkipHookRunning
	}
	if q.Headers != nil {
		out["headers"] = q.Headers
	}
	if q.Id != nil {
		out["id"] = q.Id
	}
	if q.PrimaryKey != "" {
		out["primaryKey"] = q.PrimaryKey
	}
	if q.Select != nil {
		out["select"] = q.Select
	}
	if q.Deep != nil {
		out["deep"] = q.Deep
	}
	if q.ThrowErrorIfRecordNotFound {
		out["throwErrorIfRecordNotFound"] = true
	}
	for key, value := range q.Other {
		out[key] = value
	}
	return out
}

// MarshalJSON writes what is sent.
func (q RemoveById) MarshalJSON() ([]byte, error) {
	return Marshal(q.JSON())
}

// RemoveByQuery is what `removeByQuery` takes : the table, and which of its rows are removed.
//
//	am.RemoveByQuery{Instance: "mongodb", Database: "shop", Collection: "products"}
type RemoveByQuery struct {
	// Instance name.
	//
	// Required.
	Instance string
	// Database name.
	Database string
	// Table or collection name. On PostgreSQL with its schema : "public.orders".
	Collection string
	// Same as collection.
	Table string
	// If true, it will not throw cycle error.
	//
	// true = Default in custom APIs, schedulers, migration scripts, test cases, because they can not call themselves.
	//
	// false = Default in Events & pre hooks & post hooks.
	//
	// If utility class is called from default true category like custom API, it is true, otherwise false.
	NoCycle *bool
	// Default: true, If true, it will skip pre hook & post hook running.
	SkipHookRunning *bool
	// Headers of the call : x-am-response-case, x-am-cache-control...
	Headers any
	// The rows to remove. Without it, or with `{}`, every row of the table.
	Find any
	// Default false : only `deletedRowsCount` is returned. true : `deletedRows` and `ids` too, the rows read before
	// they go.
	ReturnData bool
	// Other keys the API takes, which the struct has no field for.
	Other M
}

// JSON is the object of JSON which is sent : the fields of the RemoveByQuery which are set.
func (q RemoveByQuery) JSON() M {
	out := M{}
	if q.Instance != "" {
		out["instance"] = q.Instance
	}
	if q.Database != "" {
		out["database"] = q.Database
	}
	if q.Collection != "" {
		out["collection"] = q.Collection
	}
	if q.Table != "" {
		out["table"] = q.Table
	}
	if q.NoCycle != nil {
		out["noCycle"] = *q.NoCycle
	}
	if q.SkipHookRunning != nil {
		out["skipHookRunning"] = *q.SkipHookRunning
	}
	if q.Headers != nil {
		out["headers"] = q.Headers
	}
	if q.Find != nil {
		out["find"] = q.Find
	}
	if q.ReturnData {
		out["returnData"] = true
	}
	for key, value := range q.Other {
		out[key] = value
	}
	return out
}

// MarshalJSON writes what is sent.
func (q RemoveByQuery) MarshalJSON() ([]byte, error) {
	return Marshal(q.JSON())
}

// Distinct is what `distinct` and `distinctQuery` take : the table, and the column whose values are asked for.
//
//	am.Distinct{Instance: "mongodb", Database: "shop", Collection: "products", DistinctField: "category"}
type Distinct struct {
	// Instance name.
	//
	// Required.
	Instance string
	// Database name.
	Database string
	// Table or collection name. On PostgreSQL with its schema : "public.orders".
	Collection string
	// Same as collection.
	Table string
	// If true, it will not throw cycle error.
	//
	// true = Default in custom APIs, schedulers, migration scripts, test cases, because they can not call themselves.
	//
	// false = Default in Events & pre hooks & post hooks.
	//
	// If utility class is called from default true category like custom API, it is true, otherwise false.
	NoCycle *bool
	// Default: true, If true, it will skip pre hook & post hook running.
	SkipHookRunning *bool
	// Headers of the call : x-am-response-case, x-am-cache-control...
	Headers any
	// The column, or the columns of a combination : "first_name,pincode".
	//
	// Required.
	DistinctField string
	// 'asc' (default) or 'desc', one per column : "asc,desc". Also 1 / -1, true / false.
	Order any
	// The rows to look at (distinctQuery).
	Find any
	// Other keys the API takes, which the struct has no field for.
	Other M
}

// JSON is the object of JSON which is sent : the fields of the Distinct which are set.
func (q Distinct) JSON() M {
	out := M{}
	if q.Instance != "" {
		out["instance"] = q.Instance
	}
	if q.Database != "" {
		out["database"] = q.Database
	}
	if q.Collection != "" {
		out["collection"] = q.Collection
	}
	if q.Table != "" {
		out["table"] = q.Table
	}
	if q.NoCycle != nil {
		out["noCycle"] = *q.NoCycle
	}
	if q.SkipHookRunning != nil {
		out["skipHookRunning"] = *q.SkipHookRunning
	}
	if q.Headers != nil {
		out["headers"] = q.Headers
	}
	if q.DistinctField != "" {
		out["distinctField"] = q.DistinctField
	}
	if q.Order != nil {
		out["order"] = q.Order
	}
	if q.Find != nil {
		out["find"] = q.Find
	}
	for key, value := range q.Other {
		out[key] = value
	}
	return out
}

// MarshalJSON writes what is sent.
func (q Distinct) MarshalJSON() ([]byte, error) {
	return Marshal(q.JSON())
}

// ArrayOperations is what `arrayOperations` takes : the collection, which of its rows change, and what is done to
// their lists.
//
//	am.ArrayOperations{Instance: "mongodb", Database: "shop", Collection: "products"}
type ArrayOperations struct {
	// Instance name.
	//
	// Required.
	Instance string
	// Database name.
	Database string
	// Table or collection name. On PostgreSQL with its schema : "public.orders".
	Collection string
	// Same as collection.
	Table string
	// If true, it will not throw cycle error.
	//
	// true = Default in custom APIs, schedulers, migration scripts, test cases, because they can not call themselves.
	//
	// false = Default in Events & pre hooks & post hooks.
	//
	// If utility class is called from default true category like custom API, it is true, otherwise false.
	NoCycle *bool
	// Default: true, If true, it will skip pre hook & post hook running.
	SkipHookRunning *bool
	// Headers of the call : x-am-response-case, x-am-cache-control...
	Headers any
	// The rows to change.
	//
	// Required.
	Find any
	// The fields of the rows to answer with. Not sent by g.sys.db.arrayOperations : its rows hold `_id` and the
	// changed field.
	Select any
	// Run one after the other, each on every row `find` matches.
	//
	// Required.
	Operations []ArrayOperation
	// Other keys the API takes, which the struct has no field for.
	Other M
}

// JSON is the object of JSON which is sent : the fields of the ArrayOperations which are set.
func (q ArrayOperations) JSON() M {
	out := M{}
	if q.Instance != "" {
		out["instance"] = q.Instance
	}
	if q.Database != "" {
		out["database"] = q.Database
	}
	if q.Collection != "" {
		out["collection"] = q.Collection
	}
	if q.Table != "" {
		out["table"] = q.Table
	}
	if q.NoCycle != nil {
		out["noCycle"] = *q.NoCycle
	}
	if q.SkipHookRunning != nil {
		out["skipHookRunning"] = *q.SkipHookRunning
	}
	if q.Headers != nil {
		out["headers"] = q.Headers
	}
	if q.Find != nil {
		out["find"] = q.Find
	}
	if q.Select != nil {
		out["select"] = q.Select
	}
	if q.Operations != nil {
		out["operations"] = q.Operations
	}
	for key, value := range q.Other {
		out[key] = value
	}
	return out
}

// MarshalJSON writes what is sent.
func (q ArrayOperations) MarshalJSON() ([]byte, error) {
	return Marshal(q.JSON())
}

// ArrayOperation is one change of a list of the rows `arrayOperations` changes.
//
//	am.ArrayOperation{Operation: "push", Path: "tags"}
type ArrayOperation struct {
	// Type of array operation to perform.
	Operation string
	// Field path to the array being modified.
	Path string
	// Data to push into the array ($push operation).
	DataToPush []any
	// Query to identify items to remove from array ($pull operation).
	QueryToRemove any
	// Array of items to remove from array ($pullAll operation).
	DataToPull []any
	// Direction for pop operation. -1: Remove first element, 1: Remove last element.
	Direction int
	// Position for inserting data in push operation. Used with $each operator when dataToPush is an array.
	Position *int
	// Number of elements to keep in array after push. Must be used with $each operator. Positive: Keep first N
	// elements, Negative: Keep last N elements.
	Slice *int
	// Sort order to apply after push. Must be used with $each operator.
	Sort int
	// Object to be used with $set operator for updating array elements.
	DataToSet any
	// Array of filter objects for identifying specific array elements. Used with $set operator to conditionally update
	// array items.
	ArrayFilters []any
	// When true and value not found in $set operation, inserts new value.
	//
	// Default : false
	Upsert bool
	// Other keys the API takes, which the struct has no field for.
	Other M
}

// JSON is the object of JSON which is sent : the fields of the ArrayOperation which are set.
func (q ArrayOperation) JSON() M {
	out := M{}
	if q.Operation != "" {
		out["operation"] = q.Operation
	}
	if q.Path != "" {
		out["path"] = q.Path
	}
	if q.DataToPush != nil {
		out["dataToPush"] = q.DataToPush
	}
	if q.QueryToRemove != nil {
		out["queryToRemove"] = q.QueryToRemove
	}
	if q.DataToPull != nil {
		out["dataToPull"] = q.DataToPull
	}
	if q.Direction != 0 {
		out["direction"] = q.Direction
	}
	if q.Position != nil {
		out["position"] = *q.Position
	}
	if q.Slice != nil {
		out["slice"] = *q.Slice
	}
	if q.Sort != 0 {
		out["sort"] = q.Sort
	}
	if q.DataToSet != nil {
		out["dataToSet"] = q.DataToSet
	}
	if q.ArrayFilters != nil {
		out["arrayFilters"] = q.ArrayFilters
	}
	if q.Upsert {
		out["upsert"] = true
	}
	for key, value := range q.Other {
		out[key] = value
	}
	return out
}

// MarshalJSON writes what is sent.
func (q ArrayOperation) MarshalJSON() ([]byte, error) {
	return Marshal(q.JSON())
}

// DeepItem is one item of `deep` : the column whose id is replaced by the row it names.
//
//	am.DeepItem{SKey: "customer_id"}
type DeepItem struct {
	// The column of this table which holds the id of the related row (the source key). Required.
	//
	// Required.
	SKey string
	// Source column for virtual field deep population. Specifies which column value is used to compare with
	// t_keyColumnVirtualLinker in the target collection.
	SKeyColumnVirtualLinker string
	// Instance of the related table. The one of this table when absent.
	TInstance string
	// Database of the related table. The one of this table when absent.
	TDb string
	// The related table or collection. Not needed when the schema of `s_key` names it.
	TCol string
	// The column of the related table to match. Its primary key when absent.
	TKey string
	// Column in target table that holds data linking to the current table.
	TKeyColumnVirtualLinker string
	// Nested deep population configuration.
	Deep any
	// Fields to select from the populated data.
	Select any
	// When true, populates as an array of objects; otherwise as a single object.
	IsMultiple bool
	// Filter criteria for the populated data.
	Find any
	// Sort order for the populated data.
	Sort any
	// Number of records to skip in the populated data. Note: Cannot be directly supported in queries because all IDs
	// are fetched at once. Skip and limit are processed while setting multiple data.
	Skip int
	// Maximum number of records in the populated data. Note: Cannot be directly supported in queries because all IDs
	// are fetched at once. Skip and limit are processed while setting multiple data.
	Limit int
	// Data fetching strategy for virtual fields (isVirtualField: true).
	//
	// - `chunk`: Fetches data in chunks from database (default method with chunk size = 1000)
	//
	// - `one_by_one`: Fetches nested data individually for each object (use when applying limit & skip with large
	// datasets)
	FetchingTechnique string
	// Configuration options for the fetching technique. Only applicable when field has isVirtualField: true in schema.
	FetchingTechniqueSettings any
	// Other keys the API takes, which the struct has no field for.
	Other M
}

// JSON is the object of JSON which is sent : the fields of the DeepItem which are set.
func (q DeepItem) JSON() M {
	out := M{}
	if q.SKey != "" {
		out["s_key"] = q.SKey
	}
	if q.SKeyColumnVirtualLinker != "" {
		out["s_keyColumnVirtualLinker"] = q.SKeyColumnVirtualLinker
	}
	if q.TInstance != "" {
		out["t_instance"] = q.TInstance
	}
	if q.TDb != "" {
		out["t_db"] = q.TDb
	}
	if q.TCol != "" {
		out["t_col"] = q.TCol
	}
	if q.TKey != "" {
		out["t_key"] = q.TKey
	}
	if q.TKeyColumnVirtualLinker != "" {
		out["t_keyColumnVirtualLinker"] = q.TKeyColumnVirtualLinker
	}
	if q.Deep != nil {
		out["deep"] = q.Deep
	}
	if q.Select != nil {
		out["select"] = q.Select
	}
	if q.IsMultiple {
		out["isMultiple"] = true
	}
	if q.Find != nil {
		out["find"] = q.Find
	}
	if q.Sort != nil {
		out["sort"] = q.Sort
	}
	if q.Skip != 0 {
		out["skip"] = q.Skip
	}
	if q.Limit != 0 {
		out["limit"] = q.Limit
	}
	if q.FetchingTechnique != "" {
		out["fetchingTechnique"] = q.FetchingTechnique
	}
	if q.FetchingTechniqueSettings != nil {
		out["fetchingTechniqueSettings"] = q.FetchingTechniqueSettings
	}
	for key, value := range q.Other {
		out[key] = value
	}
	return out
}

// MarshalJSON writes what is sent.
func (q DeepItem) MarshalJSON() ([]byte, error) {
	return Marshal(q.JSON())
}

// CallExternalApi is what `callExternalApi` takes : the request of HTTP to send.
//
//	am.CallExternalApi{Url: "https://api.example.com/customers/42"}
type CallExternalApi struct {
	// Target API endpoint URL.
	//
	// Required.
	Url string
	// HTTP method for the request.
	//
	// Default : 'GET'
	Method string
	// Request timeout in milliseconds.
	Timeout int
	// Request body payload : an object or an array is sent as JSON, a text as it is. `bodyType` sends it as a form, as
	// a form of several parts with files, as XML or as bytes.
	Body any
	// URL query parameters.
	QueryParams any
	// HTTP request headers.
	Headers any
	// Unique identifier for this API call (useful for referencing in pre/post processing).
	Id string
	// Data transformations to apply before making the request.
	PreProcess []DataProcess
	// Data transformations to apply after receiving the response.
	PostProcess []DataProcess
	// Values for the placeholders of the URL : `{ id: 42 }` fills `:id` and `{id}` of
	// 'https://api.example.com/customers/:id'. Each value is written as a part of a path (`a/b` is `a%2Fb`).
	PathParams any
	// How a list of `queryParams` is written : 'json' is `ids=[1,2]`, 'repeat' is `ids=1&ids=2`, 'brackets' is
	// `ids[]=1&ids[]=2`, 'comma' is `ids=1,2`.
	//
	// Default : 'json'
	QueryArrayFormat string
	// The form the body is sent in : 'json', 'form' (application/x-www-form-urlencoded), 'multipart'
	// (multipart/form-data : every key of the body is a field, and `{ file: 'reports/a.pdf' }` a file of the uploads
	// folder), 'text', 'xml', or 'binary' (bytes, their Base64 text, or `{ file }`). Without it an object is sent as
	// JSON, or as the form its `content-type` header names, and a text as it is.
	BodyType string
	// Who asks : `{ type: 'basic', username, password }`, `{ type: 'bearer', token }`, `{ type: 'apiKey', name, value,
	// in: 'header' | 'query' }`, or `{ type: 'oauth2', tokenUrl, clientId, clientSecret, scope }`, whose token is
	// asked for, kept until it ends and renewed when the API refuses it.
	Auth any
	// How the body of the answer is given : 'auto' (JSON when it is JSON, else its text, and its bytes when it is no
	// text), 'json' (anything else is an error), 'text', 'base64' (its bytes as Base64 text) or 'buffer' (its bytes).
	//
	// Default : 'auto'
	ResponseType string
	// Saves the body of the answer as a file of the uploads folder, and answers with `file` : `true` for a place of
	// its own, the place of the file ('reports/a.pdf'), a folder ('reports/'), or `{ path, fileName }`. Redirects are
	// followed. An answer whose status is not 200 to 299 is no file : it is given as any other answer.
	Download any
	// Follows the redirects of the answer : `true` for 10 at most, or how many. Another server is not sent the
	// `authorization` and `cookie` headers.
	//
	// Default : false
	FollowRedirects any
	// Sends the request again when it failed : how many times, or `{ count, delay, factor, maxDelay, statusCodes,
	// onNetworkError }`. The statuses 408, 429, 500, 502, 503 and 504 are tried again, and a request which got no
	// answer ; a `Retry-After` header of the answer is waited for.
	Retry any
	// Throws when the status of the answer is 400 or above : the error has the status as its `code`, and the
	// `statusCode`, the `headers` and the `body` of the answer.
	//
	// Default : false
	ThrowOnError bool
	// The call may fail : a failure is not thrown, the answer has `ok: false` and the `error`, and the calls after it
	// run.
	//
	// Default : false
	AllowFailure bool
	// The most bytes of the answer : 64 MB when it is not given, 2 GB for a `download`.
	MaxResponseSize int
	// The address has to be on the internet : for one somebody typed (a webhook, a domain). The server looks it up
	// once and refuses it when it leads to the machine itself, to a private network or to the metadata of a cloud, and
	// so does each redirect which is followed. The error says no more than that.
	//
	// Default : false
	OnlyPublicAddresses bool
	// Other keys the API takes, which the struct has no field for.
	Other M
}

// JSON is the object of JSON which is sent : the fields of the CallExternalApi which are set.
func (q CallExternalApi) JSON() M {
	out := M{}
	if q.Url != "" {
		out["url"] = q.Url
	}
	if q.Method != "" {
		out["method"] = q.Method
	}
	if q.Timeout != 0 {
		out["timeout"] = q.Timeout
	}
	if q.Body != nil {
		out["body"] = q.Body
	}
	if q.QueryParams != nil {
		out["queryParams"] = q.QueryParams
	}
	if q.Headers != nil {
		out["headers"] = q.Headers
	}
	if q.Id != "" {
		out["id"] = q.Id
	}
	if q.PreProcess != nil {
		out["preProcess"] = q.PreProcess
	}
	if q.PostProcess != nil {
		out["postProcess"] = q.PostProcess
	}
	if q.PathParams != nil {
		out["pathParams"] = q.PathParams
	}
	if q.QueryArrayFormat != "" {
		out["queryArrayFormat"] = q.QueryArrayFormat
	}
	if q.BodyType != "" {
		out["bodyType"] = q.BodyType
	}
	if q.Auth != nil {
		out["auth"] = q.Auth
	}
	if q.ResponseType != "" {
		out["responseType"] = q.ResponseType
	}
	if q.Download != nil {
		out["download"] = q.Download
	}
	if q.FollowRedirects != nil {
		out["followRedirects"] = q.FollowRedirects
	}
	if q.Retry != nil {
		out["retry"] = q.Retry
	}
	if q.ThrowOnError {
		out["throwOnError"] = true
	}
	if q.AllowFailure {
		out["allowFailure"] = true
	}
	if q.MaxResponseSize != 0 {
		out["maxResponseSize"] = q.MaxResponseSize
	}
	if q.OnlyPublicAddresses {
		out["onlyPublicAddresses"] = true
	}
	for key, value := range q.Other {
		out[key] = value
	}
	return out
}

// MarshalJSON writes what is sent.
func (q CallExternalApi) MarshalJSON() ([]byte, error) {
	return Marshal(q.JSON())
}

// DataProcess is A value copied between the calls of `callExternalApi`.
//
//	am.DataProcess{From: "saveApi.output.body.id", To: "setApi.body.customerId"}
type DataProcess struct {
	// Source path for data extraction.
	//
	// Example : '1.resp.id' - Get 'id' from response of API call with id='1'
	From string
	// Destination path for data placement.
	//
	// Example : 'body.orderId' - Set 'orderId' in request body
	To string
	// Other keys the API takes, which the struct has no field for.
	Other M
}

// JSON is the object of JSON which is sent : the fields of the DataProcess which are set.
func (q DataProcess) JSON() M {
	out := M{}
	if q.From != "" {
		out["from"] = q.From
	}
	if q.To != "" {
		out["to"] = q.To
	}
	for key, value := range q.Other {
		out[key] = value
	}
	return out
}

// MarshalJSON writes what is sent.
func (q DataProcess) MarshalJSON() ([]byte, error) {
	return Marshal(q.JSON())
}

// GetToken is what `getToken` takes : who asks for a token.
//
//	am.GetToken{U: "api_user", P: "its_password"}
type GetToken struct {
	// Name of token generator
	Name string
	// Username.
	U string
	// Password.
	P string
	// Refresh token for obtaining a new access token without re-authenticating.
	RefreshToken string
	// Token expiration time in seconds. Used to get only AM user token.
	ExpiresInSeconds int
	// Other keys the API takes, which the struct has no field for.
	Other M
}

// JSON is the object of JSON which is sent : the fields of the GetToken which are set.
func (q GetToken) JSON() M {
	out := M{}
	if q.Name != "" {
		out["name"] = q.Name
	}
	if q.U != "" {
		out["u"] = q.U
	}
	if q.P != "" {
		out["p"] = q.P
	}
	if q.RefreshToken != "" {
		out["refresh_token"] = q.RefreshToken
	}
	if q.ExpiresInSeconds != 0 {
		out["expiresInSeconds"] = q.ExpiresInSeconds
	}
	for key, value := range q.Other {
		out[key] = value
	}
	return out
}

// MarshalJSON writes what is sent.
func (q GetToken) MarshalJSON() ([]byte, error) {
	return Marshal(q.JSON())
}

// ExecuteQuery is what `executeQuery` takes : the instance, and the query of its database.
//
//	am.ExecuteQuery{Instance: "mongodb", Query: "SELECT COUNT(*) AS orders FROM inventory.orders"}
type ExecuteQuery struct {
	// Instance name.
	//
	// Required.
	Instance string
	// Required on PostgreSQL and MongoDB.
	Database string
	// Table or collection name. On PostgreSQL with its schema : "public.orders".
	Collection string
	// You can give SQL query for SQL based databases.
	//
	// PostgreSQL = { text: "SELECT * FROM tasks WHERE owner = $1", values: [owner] } keeps the values apart from the
	// SQL.
	//
	// MongoDB = You can give object which will be passed in "command" function. ex:
	// https://www.mongodb.com/docs/drivers/node/current/usage-examples/command/ Supported commands :
	// https://www.mongodb.com/docs/v6.0/reference/command/
	//
	// Required.
	Query any
	// Headers of the call : x-am-response-case, x-am-cache-control...
	Headers any
	// Other keys the API takes, which the struct has no field for.
	Other M
}

// JSON is the object of JSON which is sent : the fields of the ExecuteQuery which are set.
func (q ExecuteQuery) JSON() M {
	out := M{}
	if q.Instance != "" {
		out["instance"] = q.Instance
	}
	if q.Database != "" {
		out["database"] = q.Database
	}
	if q.Collection != "" {
		out["collection"] = q.Collection
	}
	if q.Query != nil {
		out["query"] = q.Query
	}
	if q.Headers != nil {
		out["headers"] = q.Headers
	}
	for key, value := range q.Other {
		out[key] = value
	}
	return out
}

// MarshalJSON writes what is sent.
func (q ExecuteQuery) MarshalJSON() ([]byte, error) {
	return Marshal(q.JSON())
}

// GetTableMeta is what `getTableMeta` takes : the table whose columns are asked for.
//
//	am.GetTableMeta{Instance: "mongodb", Database: "shop", Collection: "products"}
type GetTableMeta struct {
	// Instance name.
	//
	// Required.
	Instance string
	// Database name.
	Database string
	// Table or collection name. On PostgreSQL with its schema : "public.orders".
	Collection string
	// Same as collection.
	Table string
	// If true, it will not throw cycle error.
	//
	// true = Default in custom APIs, schedulers, migration scripts, test cases, because they can not call themselves.
	//
	// false = Default in Events & pre hooks & post hooks.
	//
	// If utility class is called from default true category like custom API, it is true, otherwise false.
	NoCycle *bool
	// Default: true, If true, it will skip pre hook & post hook running.
	SkipHookRunning *bool
	// Other keys the API takes, which the struct has no field for.
	Other M
}

// JSON is the object of JSON which is sent : the fields of the GetTableMeta which are set.
func (q GetTableMeta) JSON() M {
	out := M{}
	if q.Instance != "" {
		out["instance"] = q.Instance
	}
	if q.Database != "" {
		out["database"] = q.Database
	}
	if q.Collection != "" {
		out["collection"] = q.Collection
	}
	if q.Table != "" {
		out["table"] = q.Table
	}
	if q.NoCycle != nil {
		out["noCycle"] = *q.NoCycle
	}
	if q.SkipHookRunning != nil {
		out["skipHookRunning"] = *q.SkipHookRunning
	}
	for key, value := range q.Other {
		out[key] = value
	}
	return out
}

// MarshalJSON writes what is sent.
func (q GetTableMeta) MarshalJSON() ([]byte, error) {
	return Marshal(q.JSON())
}

// CreateIndexes is what `createIndexes` takes : the indexes to create.
//
//	am.CreateIndexes{}
type CreateIndexes struct {
	// The indexes to create.
	//
	// Required.
	Indexes []IndexDefinition
	// Default true : an index which exists already (same name, or same fields) is reported as EXISTS, not created
	// twice.
	IfNotExists *bool
	// Default true : a failed index does not stop the others, its result says FAILED. False : the first failure
	// throws.
	ContinueOnError *bool
	// Default true : a field the database can not put in a plain index (TEXT, BLOB, JSON...) makes the index SKIPPED
	// instead of FAILED.
	SkipUnindexable *bool
	// Who asks, for the index log : "MIGRATION_SCRIPT" from a migration script, "SYSTEM_API" when missing.
	Source string
	// Other keys the API takes, which the struct has no field for.
	Other M
}

// JSON is the object of JSON which is sent : the fields of the CreateIndexes which are set.
func (q CreateIndexes) JSON() M {
	out := M{}
	if q.Indexes != nil {
		out["indexes"] = q.Indexes
	}
	if q.IfNotExists != nil {
		out["ifNotExists"] = *q.IfNotExists
	}
	if q.ContinueOnError != nil {
		out["continueOnError"] = *q.ContinueOnError
	}
	if q.SkipUnindexable != nil {
		out["skipUnindexable"] = *q.SkipUnindexable
	}
	if q.Source != "" {
		out["source"] = q.Source
	}
	for key, value := range q.Other {
		out[key] = value
	}
	return out
}

// MarshalJSON writes what is sent.
func (q CreateIndexes) MarshalJSON() ([]byte, error) {
	return Marshal(q.JSON())
}

// IndexDefinition is an index of `createIndexes`, in the words every database understands.
//
//	am.IndexDefinition{Instance: "mongodb", Database: "shop", Collection: "products"}
type IndexDefinition struct {
	// Instance name.
	//
	// Required.
	Instance string
	// Database name.
	//
	// Required.
	Database string
	// Table or collection. On PostgreSQL with its schema : "public.orders".
	Collection string
	// Same as collection, for those who think in tables.
	Table string
	// Given to the index. When missing a deterministic one is built from the table and the fields.
	Name string
	// The columns of the index, in their order.
	//
	// Required.
	Fields []IndexField
	// true : no two rows may hold the same values in the columns of the index.
	Unique bool
	// The rows the index holds, when it does not hold them all : columns with the values they have, joined by and.
	// "One open operation per environment" is a unique index on the environment with { state: 'OPEN' }. Compared with
	// $eq, $ne, $gt, $gte, $lt, $lte, $in and $exists ; null is a column without a value. MongoDB and PostgreSQL keep
	// it for every index, MySQL and MariaDB for a unique one.
	Where any
	// Kind of index of the database : MySQL and MariaDB FULLTEXT or SPATIAL, PostgreSQL btree, hash, gist, gin, spgist
	// or brin. A plain index when missing.
	Type string
	// MySQL and MariaDB only : BTREE or HASH.
	Method string
	// Other keys the API takes, which the struct has no field for.
	Other M
}

// JSON is the object of JSON which is sent : the fields of the IndexDefinition which are set.
func (q IndexDefinition) JSON() M {
	out := M{}
	if q.Instance != "" {
		out["instance"] = q.Instance
	}
	if q.Database != "" {
		out["database"] = q.Database
	}
	if q.Collection != "" {
		out["collection"] = q.Collection
	}
	if q.Table != "" {
		out["table"] = q.Table
	}
	if q.Name != "" {
		out["name"] = q.Name
	}
	if q.Fields != nil {
		out["fields"] = q.Fields
	}
	if q.Unique {
		out["unique"] = true
	}
	if q.Where != nil {
		out["where"] = q.Where
	}
	if q.Type != "" {
		out["type"] = q.Type
	}
	if q.Method != "" {
		out["method"] = q.Method
	}
	for key, value := range q.Other {
		out[key] = value
	}
	return out
}

// MarshalJSON writes what is sent.
func (q IndexDefinition) MarshalJSON() ([]byte, error) {
	return Marshal(q.JSON())
}

// IndexField is A column of an index of `createIndexes`.
//
//	am.IndexField{Name: "email"}
type IndexField struct {
	// Column of a table, or field of a collection ("address.city" reaches into a document on MongoDB).
	//
	// Required.
	Name string
	// ASC (when missing) or DESC ; HASHED and TEXT on MongoDB only.
	Order string
	// PostgreSQL only : NULLS FIRST instead of NULLS LAST.
	NullsFirst bool
	// Other keys the API takes, which the struct has no field for.
	Other M
}

// JSON is the object of JSON which is sent : the fields of the IndexField which are set.
func (q IndexField) JSON() M {
	out := M{}
	if q.Name != "" {
		out["name"] = q.Name
	}
	if q.Order != "" {
		out["order"] = q.Order
	}
	if q.NullsFirst {
		out["nullsFirst"] = true
	}
	for key, value := range q.Other {
		out[key] = value
	}
	return out
}

// MarshalJSON writes what is sent.
func (q IndexField) MarshalJSON() ([]byte, error) {
	return Marshal(q.JSON())
}

// DropIndexes is what `dropIndexes` takes : the table, and the names of its indexes to drop.
//
//	am.DropIndexes{Instance: "mongodb", Database: "shop", Collection: "products"}
type DropIndexes struct {
	// Instance name.
	//
	// Required.
	Instance string
	// Database name.
	//
	// Required.
	Database string
	// Table or collection name. On PostgreSQL with its schema : "public.orders".
	Collection string
	// Same as collection.
	Table string
	// Names of the indexes to drop.
	//
	// Required.
	Indexes []string
	// Default true : a missing index is reported as NOT_FOUND.
	IfExists *bool
	// Default true.
	ContinueOnError *bool
	// Other keys the API takes, which the struct has no field for.
	Other M
}

// JSON is the object of JSON which is sent : the fields of the DropIndexes which are set.
func (q DropIndexes) JSON() M {
	out := M{}
	if q.Instance != "" {
		out["instance"] = q.Instance
	}
	if q.Database != "" {
		out["database"] = q.Database
	}
	if q.Collection != "" {
		out["collection"] = q.Collection
	}
	if q.Table != "" {
		out["table"] = q.Table
	}
	if q.Indexes != nil {
		out["indexes"] = q.Indexes
	}
	if q.IfExists != nil {
		out["ifExists"] = *q.IfExists
	}
	if q.ContinueOnError != nil {
		out["continueOnError"] = *q.ContinueOnError
	}
	for key, value := range q.Other {
		out[key] = value
	}
	return out
}

// MarshalJSON writes what is sent.
func (q DropIndexes) MarshalJSON() ([]byte, error) {
	return Marshal(q.JSON())
}

// GetIndexes is what `getIndexes` takes : the table whose indexes are asked for.
//
//	am.GetIndexes{Instance: "mongodb", Database: "shop", Collection: "products"}
type GetIndexes struct {
	// Instance name.
	//
	// Required.
	Instance string
	// Database name.
	//
	// Required.
	Database string
	// Table or collection name. On PostgreSQL with its schema : "public.orders".
	Collection string
	// Same as collection.
	Table string
	// Other keys the API takes, which the struct has no field for.
	Other M
}

// JSON is the object of JSON which is sent : the fields of the GetIndexes which are set.
func (q GetIndexes) JSON() M {
	out := M{}
	if q.Instance != "" {
		out["instance"] = q.Instance
	}
	if q.Database != "" {
		out["database"] = q.Database
	}
	if q.Collection != "" {
		out["collection"] = q.Collection
	}
	if q.Table != "" {
		out["table"] = q.Table
	}
	for key, value := range q.Other {
		out[key] = value
	}
	return out
}

// MarshalJSON writes what is sent.
func (q GetIndexes) MarshalJSON() ([]byte, error) {
	return Marshal(q.JSON())
}

// ApplyRecordedChanges is what `applyRecordedChanges` takes : the changes the panel recorded into the migration
// script.
//
//	am.ApplyRecordedChanges{}
type ApplyRecordedChanges struct {
	// The CHANGES list of the script, in order.
	//
	// Required.
	Changes []any
	// True : nothing runs, each change says whether it would (PENDING).
	DryRun bool
	// The name of the script, kept in the log of this server.
	Script string
	// Other keys the API takes, which the struct has no field for.
	Other M
}

// JSON is the object of JSON which is sent : the fields of the ApplyRecordedChanges which are set.
func (q ApplyRecordedChanges) JSON() M {
	out := M{}
	if q.Changes != nil {
		out["changes"] = q.Changes
	}
	if q.DryRun {
		out["dryRun"] = true
	}
	if q.Script != "" {
		out["script"] = q.Script
	}
	for key, value := range q.Other {
		out[key] = value
	}
	return out
}

// MarshalJSON writes what is sent.
func (q ApplyRecordedChanges) MarshalJSON() ([]byte, error) {
	return Marshal(q.JSON())
}

// GetLock is what `getLock` takes : the name of the lock, and how it is taken.
//
//	am.GetLock{Name: "…"}
type GetLock struct {
	// The name of the lock : any text of up to 256 characters, of your account only. Runs which ask for the same name
	// share the lock, on every server.
	//
	// Required.
	Name string
	// The lock frees itself this many seconds after it was taken (or kept longer), even when the code which holds it
	// never releases it : a crash, a timeout, a server which went away. 60 by default ; fractions allowed, up to 30
	// days.
	TtlSeconds float64
	// How long to wait for the lock while others hold it, in seconds : 0 (the default) answers at once. A waiting call
	// gets the lock as soon as it is released.
	WaitSeconds float64
	// How many times to ask for the lock at most. Without waitSeconds : 1 by default ; with it, as many as the wait
	// leaves room for.
	Tries int
	// The pause between two tries, in milliseconds : 100 by default. A release wakes a waiting call at once, whatever
	// the pause.
	RetryDelayMs int
	// How many runs may hold the lock at once : 1 by default (one at a time). With 3, three runs work at once and the
	// fourth waits : a limit of how many call a service together.
	MaxHolders int
	// The token of a lock you hold : getLock keeps that hold for ttlSeconds more, with the same token, and takes
	// nothing else. A hold which ended is taken again when the lock is free.
	Token string
	// Throw an error when the lock was not taken, instead of answering acquired false.
	ThrowIfNotAcquired bool
	// Other keys the API takes, which the struct has no field for.
	Other M
}

// JSON is the object of JSON which is sent : the fields of the GetLock which are set.
func (q GetLock) JSON() M {
	out := M{}
	if q.Name != "" {
		out["name"] = q.Name
	}
	if q.TtlSeconds != 0 {
		out["ttlSeconds"] = q.TtlSeconds
	}
	if q.WaitSeconds != 0 {
		out["waitSeconds"] = q.WaitSeconds
	}
	if q.Tries != 0 {
		out["tries"] = q.Tries
	}
	if q.RetryDelayMs != 0 {
		out["retryDelayMs"] = q.RetryDelayMs
	}
	if q.MaxHolders != 0 {
		out["maxHolders"] = q.MaxHolders
	}
	if q.Token != "" {
		out["token"] = q.Token
	}
	if q.ThrowIfNotAcquired {
		out["throwIfNotAcquired"] = true
	}
	for key, value := range q.Other {
		out[key] = value
	}
	return out
}

// MarshalJSON writes what is sent.
func (q GetLock) MarshalJSON() ([]byte, error) {
	return Marshal(q.JSON())
}

// VerifySignature is what `verifySignature` takes : the secret, what the caller signed, and the signature it sent.
//
//	am.VerifySignature{Secret: "…", Signature: "…"}
type VerifySignature struct {
	// The secret you share with the caller. An empty one is an error : it would let everybody in.
	//
	// Required.
	Secret string
	// What the caller signed : the body as it came, often with a time before it. Without it, `signature` is a shared
	// key : compared with the secret itself.
	Payload string
	// 'utf8' (the default), or 'base64' for a payload like `g.req.rawBody`.
	PayloadEncoding string
	// The signature as the caller sent it, in hex or in Base64. What stands before it (`sha256=`) is left out.
	//
	// Required.
	Signature string
	// The hash of the HMAC : 'sha256' by default.
	Algorithm string
	// When the caller signed it (seconds or milliseconds since 1970, or a date), for a signature which counts for a
	// while only. Sign it with the payload, else anybody can change it.
	Timestamp any
	// With `timestamp` : how old a signature may be. 300 by default.
	ToleranceSeconds int
	// Other keys the API takes, which the struct has no field for.
	Other M
}

// JSON is the object of JSON which is sent : the fields of the VerifySignature which are set.
func (q VerifySignature) JSON() M {
	out := M{}
	if q.Secret != "" {
		out["secret"] = q.Secret
	}
	if q.Payload != "" {
		out["payload"] = q.Payload
	}
	if q.PayloadEncoding != "" {
		out["payloadEncoding"] = q.PayloadEncoding
	}
	if q.Signature != "" {
		out["signature"] = q.Signature
	}
	if q.Algorithm != "" {
		out["algorithm"] = q.Algorithm
	}
	if q.Timestamp != nil {
		out["timestamp"] = q.Timestamp
	}
	if q.ToleranceSeconds != 0 {
		out["toleranceSeconds"] = q.ToleranceSeconds
	}
	for key, value := range q.Other {
		out[key] = value
	}
	return out
}

// MarshalJSON writes what is sent.
func (q VerifySignature) MarshalJSON() ([]byte, error) {
	return Marshal(q.JSON())
}

// IsValidDataForTable is what `isValidDataForTable` takes : the table, and the data its schema checks.
//
//	am.IsValidDataForTable{Instance: "mongodb", Database: "shop", Collection: "products"}
type IsValidDataForTable struct {
	// Instance name.
	//
	// Required.
	Instance string
	// Database name.
	Database string
	// Table or collection name. On PostgreSQL with its schema : "public.orders".
	Collection string
	// Same as collection.
	Table string
	// If true, it will not throw cycle error.
	//
	// true = Default in custom APIs, schedulers, migration scripts, test cases, because they can not call themselves.
	//
	// false = Default in Events & pre hooks & post hooks.
	//
	// If utility class is called from default true category like custom API, it is true, otherwise false.
	NoCycle *bool
	// Default: true, If true, it will skip pre hook & post hook running.
	SkipHookRunning *bool
	// One object, or an array of objects : then one error list per object.
	//
	// Required.
	Data any
	// 'SAVE' (default) : the required fields must be there. 'UPDATE' : only the fields present are checked.
	SendingTo string
	// Other keys the API takes, which the struct has no field for.
	Other M
}

// JSON is the object of JSON which is sent : the fields of the IsValidDataForTable which are set.
func (q IsValidDataForTable) JSON() M {
	out := M{}
	if q.Instance != "" {
		out["instance"] = q.Instance
	}
	if q.Database != "" {
		out["database"] = q.Database
	}
	if q.Collection != "" {
		out["collection"] = q.Collection
	}
	if q.Table != "" {
		out["table"] = q.Table
	}
	if q.NoCycle != nil {
		out["noCycle"] = *q.NoCycle
	}
	if q.SkipHookRunning != nil {
		out["skipHookRunning"] = *q.SkipHookRunning
	}
	if q.Data != nil {
		out["data"] = q.Data
	}
	if q.SendingTo != "" {
		out["sendingTo"] = q.SendingTo
	}
	for key, value := range q.Other {
		out[key] = value
	}
	return out
}

// MarshalJSON writes what is sent.
func (q IsValidDataForTable) MarshalJSON() ([]byte, error) {
	return Marshal(q.JSON())
}

// IsValidDataForCustomAPI is what `isValidDataForCustomAPI` takes : the custom API, and the data its schema checks.
//
//	am.IsValidDataForCustomAPI{Name: "orders"}
type IsValidDataForCustomAPI struct {
	// Name of the custom API.
	//
	// Required.
	Name string
	// The data to check.
	//
	// Required.
	Data any
	// 'BODY' : against the schema of the body of the API. 'QUERY_PARAMS' : against the schema of its query params.
	//
	// Required.
	Type string
	// Other keys the API takes, which the struct has no field for.
	Other M
}

// JSON is the object of JSON which is sent : the fields of the IsValidDataForCustomAPI which are set.
func (q IsValidDataForCustomAPI) JSON() M {
	out := M{}
	if q.Name != "" {
		out["name"] = q.Name
	}
	if q.Data != nil {
		out["data"] = q.Data
	}
	if q.Type != "" {
		out["type"] = q.Type
	}
	for key, value := range q.Other {
		out[key] = value
	}
	return out
}

// MarshalJSON writes what is sent.
func (q IsValidDataForCustomAPI) MarshalJSON() ([]byte, error) {
	return Marshal(q.JSON())
}

// IsValidConnectionString is what `isValidConnectionString` takes : the connection string to try, and the kind of
// its database.
//
//	am.IsValidConnectionString{ConnectionString: "mongodb://localhost:27017", InstanceType: "MONGO_DB"}
type IsValidConnectionString struct {
	// The connection string to try.
	//
	// Required.
	ConnectionString string
	// The kind of its database : 'MONGO_DB', 'MYSQL_DB', 'MARIA_DB' or 'POSTGRE_SQL_DB'.
	//
	// Required.
	InstanceType string
	// Other keys the API takes, which the struct has no field for.
	Other M
}

// JSON is the object of JSON which is sent : the fields of the IsValidConnectionString which are set.
func (q IsValidConnectionString) JSON() M {
	out := M{}
	if q.ConnectionString != "" {
		out["connectionString"] = q.ConnectionString
	}
	if q.InstanceType != "" {
		out["instanceType"] = q.InstanceType
	}
	for key, value := range q.Other {
		out[key] = value
	}
	return out
}

// MarshalJSON writes what is sent.
func (q IsValidConnectionString) MarshalJSON() ([]byte, error) {
	return Marshal(q.JSON())
}

// SetKey is one key `setKeys` writes.
//
//	am.SetKey{Key: "captcha:42", Value: "4821"}
type SetKey struct {
	// The key.
	//
	// Required.
	Key string
	// Its value, a text.
	Value string
	// The seconds before the key expires.
	Ttl int
	// true : the key is written only when it does not exist yet. Together with a ttl.
	NX bool
	// Other keys the API takes, which the struct has no field for.
	Other M
}

// JSON is the object of JSON which is sent : the fields of the SetKey which are set.
func (q SetKey) JSON() M {
	out := M{}
	if q.Key != "" {
		out["key"] = q.Key
	}
	if q.Value != "" {
		out["value"] = q.Value
	}
	if q.Ttl != 0 {
		out["ttl"] = q.Ttl
	}
	if q.NX {
		out["NX"] = true
	}
	for key, value := range q.Other {
		out[key] = value
	}
	return out
}

// MarshalJSON writes what is sent.
func (q SetKey) MarshalJSON() ([]byte, error) {
	return Marshal(q.JSON())
}

// ResetCacheDB is what `resetCacheDB` takes : the table, the database or the instance whose cached answers are
// removed.
//
//	am.ResetCacheDB{Instance: "mongodb", Database: "shop", Collection: "products"}
type ResetCacheDB struct {
	// Instance name.
	//
	// Required.
	Instance string
	// Database name.
	Database string
	// Table or collection name. On PostgreSQL with its schema : "public.orders".
	Collection string
	// Same as collection.
	Table string
	// If true, it will not throw cycle error.
	//
	// true = Default in custom APIs, schedulers, migration scripts, test cases, because they can not call themselves.
	//
	// false = Default in Events & pre hooks & post hooks.
	//
	// If utility class is called from default true category like custom API, it is true, otherwise false.
	NoCycle *bool
	// Default: true, If true, it will skip pre hook & post hook running.
	SkipHookRunning *bool
	// Other keys the API takes, which the struct has no field for.
	Other M
}

// JSON is the object of JSON which is sent : the fields of the ResetCacheDB which are set.
func (q ResetCacheDB) JSON() M {
	out := M{}
	if q.Instance != "" {
		out["instance"] = q.Instance
	}
	if q.Database != "" {
		out["database"] = q.Database
	}
	if q.Collection != "" {
		out["collection"] = q.Collection
	}
	if q.Table != "" {
		out["table"] = q.Table
	}
	if q.NoCycle != nil {
		out["noCycle"] = *q.NoCycle
	}
	if q.SkipHookRunning != nil {
		out["skipHookRunning"] = *q.SkipHookRunning
	}
	for key, value := range q.Other {
		out[key] = value
	}
	return out
}

// MarshalJSON writes what is sent.
func (q ResetCacheDB) MarshalJSON() ([]byte, error) {
	return Marshal(q.JSON())
}

// RunCustomApi is what `runCustomApi` takes : the custom API, and the request it is run with.
//
//	am.RunCustomApi{Name: "orders"}
type RunCustomApi struct {
	// Name of the custom API.
	//
	// Required.
	Name string
	// Version of the API to run (`version` or `name` of the version). Default : the code the API serves now.
	Version string
	// The body of the request the API is run with.
	Body any
	// Its query parameters.
	Query any
	// Path parameters of the API.
	Params any
	// Its headers.
	Headers any
	// Other keys the API takes, which the struct has no field for.
	Other M
}

// JSON is the object of JSON which is sent : the fields of the RunCustomApi which are set.
func (q RunCustomApi) JSON() M {
	out := M{}
	if q.Name != "" {
		out["name"] = q.Name
	}
	if q.Version != "" {
		out["version"] = q.Version
	}
	if q.Body != nil {
		out["body"] = q.Body
	}
	if q.Query != nil {
		out["query"] = q.Query
	}
	if q.Params != nil {
		out["params"] = q.Params
	}
	if q.Headers != nil {
		out["headers"] = q.Headers
	}
	for key, value := range q.Other {
		out[key] = value
	}
	return out
}

// MarshalJSON writes what is sent.
func (q RunCustomApi) MarshalJSON() ([]byte, error) {
	return Marshal(q.JSON())
}

// Mock is A mock written in the code of a test case, next to the small test (`mocks: [...]`) or added while it runs
// (`g.sys.test.mock(...)`). It answers a `g.sys` call instead of the real API.
//
//	am.Mock{Method: "db.getAll"}
type Mock struct {
	// The mocked call : the id of the API (`SCHEMA_GET_ALL`) or its name in code (`g.sys.db.getAll`, `db.getAll`).
	//
	// Required.
	Method string
	// When the mock applies : one entry per argument of the call, in order. An object matches an argument which has
	// (at least) the same keys with the same values, at any depth, a string, a number or a boolean must be equal, a
	// function is called with the argument and must return true. No `when` : the mock answers every call of the
	// method.
	When any
	// The answer : a value, or a function called with the arguments of the call : what it returns is the answer, what
	// it throws the failure of the call.
	Return any
	// The call fails with these errors instead, as the API would fail : a text (the message), an error `{ message,
	// code }`, a list of errors, or `true`. An error without a `code` has 500.
	Error any
	// The mock answers this many calls, then the next mock (or the real API) answers. No `times` : every call.
	Times int
	// Other keys the API takes, which the struct has no field for.
	Other M
}

// JSON is the object of JSON which is sent : the fields of the Mock which are set.
func (q Mock) JSON() M {
	out := M{}
	if q.Method != "" {
		out["method"] = q.Method
	}
	if q.When != nil {
		out["when"] = q.When
	}
	if q.Return != nil {
		out["return"] = q.Return
	}
	if q.Error != nil {
		out["error"] = q.Error
	}
	if q.Times != 0 {
		out["times"] = q.Times
	}
	for key, value := range q.Other {
		out[key] = value
	}
	return out
}

// MarshalJSON writes what is sent.
func (q Mock) MarshalJSON() ([]byte, error) {
	return Marshal(q.JSON())
}

// ───────────────────────────────────────── what the calls answer ─────────────────────────────────────────

// ApiResponse is the whole answer of a call : whether it succeeded, its data or its errors, its status code.
type ApiResponse[T any] struct {
	// What the API answers.
	Data T
	// With getTotalCount : the rows the filter matches, before skip and limit.
	TotalCount int
	// The answer encrypted, when the request asks for it (`x-am-get-encrypted-data`).
	EncryptedData string
	// The errors of the call : it failed.
	Errors []ResponseError
	// The lines the code of the API logged.
	Logs []any
	// How the call ran : the time it took, who ran its code.
	Meta M
	// The stack traces of the errors, where the API gives them.
	StackTraceErrors []any
	// The HTTP status code of the answer.
	StatusCode int
	// Whether the call succeeded.
	Success bool
	// The warnings of the call : it succeeded, and has something to say.
	Warnings []ResponseError
	// The object of JSON as it was answered : a key the struct has no field for is read there.
	Raw M
}

// apiResponseOf is what the backend answered, as the whole answer of a call : `data` reads its data.
func apiResponseOf[T any](value any, data func(any) T) ApiResponse[T] {
	raw := AsM(value)
	var read ApiResponse[T]
	read.Data = data(raw["data"])
	read.TotalCount = int(raw.Int("totalCount"))
	read.EncryptedData = raw.String("encryptedData")
	read.Errors = responseErrorListOf(raw["errors"])
	read.Logs = raw.List("logs")
	read.Meta = raw.Map("meta")
	read.StackTraceErrors = raw.List("stackTraceErrors")
	read.StatusCode = int(raw.Int("statusCode"))
	read.Success = raw.Bool("success")
	read.Warnings = responseErrorListOf(raw["warnings"])
	read.Raw = raw
	return read
}

// MarshalJSON writes the object as it was answered.
func (r ApiResponse[T]) MarshalJSON() ([]byte, error) {
	return Marshal(r.Raw)
}

// ResponseError is error or warning details returned in API responses.
type ResponseError struct {
	// Error type classification.
	Type string
	// Field name where the error occurred.
	Field string
	// Human-readable error message.
	Message string
	// Suggested action to resolve the error or issue.
	Action string
	// The actual value that caused the error.
	Value any
	// HTTP status code associated with this error.
	Code int
	// System-generated technical error message.
	SystemMessage string
	// Array index where error occurred (for batch operations).
	DataIndex int
	// Stack trace information (may be present for debugging).
	Stack any
	// Sequence of API calls leading to this error.
	ApiCallSequence []string
	// The object of JSON as it was answered : a key the struct has no field for is read there.
	Raw M
}

// responseErrorOf is what the backend answered, as a ResponseError.
func responseErrorOf(value any) ResponseError {
	raw := AsM(value)
	var read ResponseError
	read.Type = raw.String("type")
	read.Field = raw.String("field")
	read.Message = raw.String("message")
	read.Action = raw.String("action")
	read.Value = raw["value"]
	read.Code = int(raw.Int("code"))
	read.SystemMessage = raw.String("systemMessage")
	read.DataIndex = int(raw.Int("dataIndex"))
	read.Stack = raw["stack"]
	read.ApiCallSequence = asStrings(raw["apiCallSequence"])
	read.Raw = raw
	return read
}

// MarshalJSON writes the object as it was answered.
func (r ResponseError) MarshalJSON() ([]byte, error) {
	return Marshal(r.Raw)
}

// UpdateManyResult is what `updateMany` answers.
type UpdateManyResult struct {
	// When actual update operation happens, it has value greater than 0
	UpdatedRowsCount int
	// With `returnData: true` : the rows `find` matched, as they are after the update.
	UpdatedRows []M
	// The object of JSON as it was answered : a key the struct has no field for is read there.
	Raw M
}

// updateManyResultOf is what the backend answered, as a UpdateManyResult.
func updateManyResultOf(value any) UpdateManyResult {
	raw := AsM(value)
	var read UpdateManyResult
	read.UpdatedRowsCount = int(raw.Int("updatedRowsCount"))
	read.UpdatedRows = asRows(raw["updatedRows"])
	read.Raw = raw
	return read
}

// MarshalJSON writes the object as it was answered.
func (r UpdateManyResult) MarshalJSON() ([]byte, error) {
	return Marshal(r.Raw)
}

// RemoveByQueryResult is what `removeByQuery` answers : how many rows were removed, and with `returnData` the rows
// themselves.
type RemoveByQueryResult struct {
	// With `returnData: true` : the removed rows, as they were.
	DeletedRows []M
	// How many rows were removed.
	DeletedRowsCount int
	// With `returnData: true` : their primary keys.
	Ids []any
	// The object of JSON as it was answered : a key the struct has no field for is read there.
	Raw M
}

// removeByQueryResultOf is what the backend answered, as a RemoveByQueryResult.
func removeByQueryResultOf(value any) RemoveByQueryResult {
	raw := AsM(value)
	var read RemoveByQueryResult
	read.DeletedRows = asRows(raw["deletedRows"])
	read.DeletedRowsCount = int(raw.Int("deletedRowsCount"))
	read.Ids = raw.List("ids")
	read.Raw = raw
	return read
}

// MarshalJSON writes the object as it was answered.
func (r RemoveByQueryResult) MarshalJSON() ([]byte, error) {
	return Marshal(r.Raw)
}

// ExternalApiResponse is what `callExternalApi` answers : the answer of the API it called.
type ExternalApiResponse struct {
	// The HTTP status code the API answered with.
	StatusCode int
	// The headers of its answer.
	Headers M
	// The body of its answer, parsed when it is JSON. With `responseType` : its text, its Base64, or its bytes. `null`
	// for a `download` which was saved.
	Body any
	// Whether the status says that the request went well : 200 to 299.
	Ok bool
	// The URL the answer came from, when redirects are followed (`followRedirects`, `download`).
	Url string
	// Whether a redirect was followed on the way to the answer, when redirects are followed.
	Redirected bool
	// How many times the request was sent, when `retry` is asked for.
	Attempts int
	// The file the body of the answer was saved as (`download`).
	File M
	// Why the call failed, for a call which may fail (`allowFailure`) : its `message`, and its `code` when it has one.
	Error ResponseError
	// The object of JSON as it was answered : a key the struct has no field for is read there.
	Raw M
}

// externalApiResponseOf is what the backend answered, as a ExternalApiResponse.
func externalApiResponseOf(value any) ExternalApiResponse {
	raw := AsM(value)
	var read ExternalApiResponse
	read.StatusCode = int(raw.Int("statusCode"))
	read.Headers = raw.Map("headers")
	read.Body = raw["body"]
	read.Ok = raw.Bool("ok")
	read.Url = raw.String("url")
	read.Redirected = raw.Bool("redirected")
	read.Attempts = int(raw.Int("attempts"))
	read.File = raw.Map("file")
	read.Error = responseErrorOf(raw["error"])
	read.Raw = raw
	return read
}

// MarshalJSON writes the object as it was answered.
func (r ExternalApiResponse) MarshalJSON() ([]byte, error) {
	return Marshal(r.Raw)
}

// TokenResponse is response structure for token generation API calls.
type TokenResponse struct {
	// JWT authentication token.
	Token string
	// Refresh token for obtaining new access tokens.
	RefreshToken string
	// Token expiration time.
	ExpiresIn int
	// The object of JSON as it was answered : a key the struct has no field for is read there.
	Raw M
}

// tokenResponseOf is what the backend answered, as a TokenResponse.
func tokenResponseOf(value any) TokenResponse {
	raw := AsM(value)
	var read TokenResponse
	read.Token = raw.String("token")
	read.RefreshToken = raw.String("refresh_token")
	read.ExpiresIn = int(raw.Int("expires_in"))
	read.Raw = raw
	return read
}

// MarshalJSON writes the object as it was answered.
func (r TokenResponse) MarshalJSON() ([]byte, error) {
	return Marshal(r.Raw)
}

// TableMetaField is A column of getTableMeta.
type TableMetaField struct {
	// The column.
	Name string
	// Its path : 'address.city' for a nested MongoDB field.
	Path string
	// Its type ('Number', 'String'...), or the types seen in the sample on MongoDB.
	Type any
	// MongoDB : in how many of the sampled documents the field is.
	Count int
	// Whether a value appears twice in the sample.
	HasDuplicates bool
	// The object of JSON as it was answered : a key the struct has no field for is read there.
	Raw M
}

// tableMetaFieldOf is what the backend answered, as a TableMetaField.
func tableMetaFieldOf(value any) TableMetaField {
	raw := AsM(value)
	var read TableMetaField
	read.Name = raw.String("name")
	read.Path = raw.String("path")
	read.Type = raw["type"]
	read.Count = int(raw.Int("count"))
	read.HasDuplicates = raw.Bool("has_duplicates")
	read.Raw = raw
	return read
}

// MarshalJSON writes the object as it was answered.
func (r TableMetaField) MarshalJSON() ([]byte, error) {
	return Marshal(r.Raw)
}

// IndexOperationResult is what happened to one index of a createIndexes or dropIndexes call.
type IndexOperationResult struct {
	// Instance name.
	Instance string
	// Database name.
	Database string
	// Table or collection name. On PostgreSQL with its schema : "public.orders".
	Collection string
	// Name of the index.
	Name string
	// The columns of the index.
	Fields []string
	// CREATED, EXISTS, DROPPED, NOT_FOUND, SKIPPED or FAILED.
	Status string
	// The reason of a SKIPPED, the error of a FAILED, the name of the existing index of an EXISTS.
	Message string
	// The object of JSON as it was answered : a key the struct has no field for is read there.
	Raw M
}

// indexOperationResultOf is what the backend answered, as a IndexOperationResult.
func indexOperationResultOf(value any) IndexOperationResult {
	raw := AsM(value)
	var read IndexOperationResult
	read.Instance = raw.String("instance")
	read.Database = raw.String("database")
	read.Collection = raw.String("collection")
	read.Name = raw.String("name")
	read.Fields = asStrings(raw["fields"])
	read.Status = raw.String("status")
	read.Message = raw.String("message")
	read.Raw = raw
	return read
}

// MarshalJSON writes the object as it was answered.
func (r IndexOperationResult) MarshalJSON() ([]byte, error) {
	return Marshal(r.Raw)
}

// IndexInfo is an index of a table or collection, the same shape on every database.
type IndexInfo struct {
	// Name of the index.
	Name string
	// field -> 1 (ascending), -1 (descending), or the kind of key on MongoDB ("hashed", "text").
	Key M
	// Whether no two rows may hold the same values in its columns.
	Unique bool
	// PostgreSQL : btree, hash, gin...
	Method string
	// The object of JSON as it was answered : a key the struct has no field for is read there.
	Raw M
}

// indexInfoOf is what the backend answered, as a IndexInfo.
func indexInfoOf(value any) IndexInfo {
	raw := AsM(value)
	var read IndexInfo
	read.Name = raw.String("name")
	read.Key = raw.Map("key")
	read.Unique = raw.Bool("unique")
	read.Method = raw.String("method")
	read.Raw = raw
	return read
}

// MarshalJSON writes the object as it was answered.
func (r IndexInfo) MarshalJSON() ([]byte, error) {
	return Marshal(r.Raw)
}

// RecordedChangeResult is what became of a recorded change on this server.
type RecordedChangeResult struct {
	// The id of the change.
	Id string
	// CREATE_TABLE, ALTER_TABLE...
	Operation string
	// What it does, in words.
	Summary string
	// Instance name.
	Instance string
	// Database name.
	Database string
	// Same as collection.
	Table string
	// APPLIED (made by this run : new here, or made again because what it made was not there), ALREADY_APPLIED
	// (nothing to do : there already), FAILED (see `message`), NOT_RUN (one before it failed) or PENDING (a dry run).
	Status string
	// How many of its statements ran.
	Statements int
	// How long it took.
	ExecutionTimeMS float64
	// What failed ; what was made again, or found there already.
	Message string
	// The object of JSON as it was answered : a key the struct has no field for is read there.
	Raw M
}

// recordedChangeResultOf is what the backend answered, as a RecordedChangeResult.
func recordedChangeResultOf(value any) RecordedChangeResult {
	raw := AsM(value)
	var read RecordedChangeResult
	read.Id = raw.String("id")
	read.Operation = raw.String("operation")
	read.Summary = raw.String("summary")
	read.Instance = raw.String("instance")
	read.Database = raw.String("database")
	read.Table = raw.String("table")
	read.Status = raw.String("status")
	read.Statements = int(raw.Int("statements"))
	read.ExecutionTimeMS = raw.Float("executionTimeMS")
	read.Message = raw.String("message")
	read.Raw = raw
	return read
}

// MarshalJSON writes the object as it was answered.
func (r RecordedChangeResult) MarshalJSON() ([]byte, error) {
	return Marshal(r.Raw)
}

// Lock is what `getLock` answers : whether the code holds the lock, and the token which says so.
type Lock struct {
	// Whether your code holds the lock now.
	Acquired bool
	// The name of the lock.
	Name string
	// What says that your code holds the lock : give it to releaseLock, or to getLock to keep the lock longer. Empty
	// when the lock was not taken.
	Token string
	// When the hold ends, in milliseconds since 1970. When the lock was not taken : when the first hold of the others
	// ends.
	ExpiresAt int
	// How long the lock is held, in seconds.
	TtlSeconds float64
	// How many hold the lock now, your code among them when it took it.
	Holders int
	// How many may hold it at once.
	MaxHolders int
	// How many times it was asked for.
	Tries int
	// How long the call waited for it, in milliseconds.
	WaitedMs int
	// The object of JSON as it was answered : a key the struct has no field for is read there.
	Raw M
}

// lockOf is what the backend answered, as a Lock.
func lockOf(value any) Lock {
	raw := AsM(value)
	var read Lock
	read.Acquired = raw.Bool("acquired")
	read.Name = raw.String("name")
	read.Token = raw.String("token")
	read.ExpiresAt = int(raw.Int("expiresAt"))
	read.TtlSeconds = raw.Float("ttlSeconds")
	read.Holders = int(raw.Int("holders"))
	read.MaxHolders = int(raw.Int("maxHolders"))
	read.Tries = int(raw.Int("tries"))
	read.WaitedMs = int(raw.Int("waitedMs"))
	read.Raw = raw
	return read
}

// MarshalJSON writes the object as it was answered.
func (r Lock) MarshalJSON() ([]byte, error) {
	return Marshal(r.Raw)
}

// EmittedEvent is what `emitEvent` answers : the event, with what each of its listeners returned.
type EmittedEvent struct {
	// Name of the event.
	Name string
	// What the event carries : the `g.req.eventData` of its listeners.
	EventData any
	// The listeners which were asked for. Every listener of the event ran when it is missing.
	ExecuteListeners []string
	// What each listener returned.
	OutputArr []M
	// The events this one was emitted from : an event does not start itself again.
	ExecutedEvents M
	// The object of JSON as it was answered : a key the struct has no field for is read there.
	Raw M
}

// emittedEventOf is what the backend answered, as a EmittedEvent.
func emittedEventOf(value any) EmittedEvent {
	raw := AsM(value)
	var read EmittedEvent
	read.Name = raw.String("name")
	read.EventData = raw["eventData"]
	read.ExecuteListeners = asStrings(raw["executeListeners"])
	read.OutputArr = asRows(raw["outputArr"])
	read.ExecutedEvents = raw.Map("executedEvents")
	read.Raw = raw
	return read
}

// MarshalJSON writes the object as it was answered.
func (r EmittedEvent) MarshalJSON() ([]byte, error) {
	return Marshal(r.Raw)
}

// Checked is what a check answers : whether it passed, and why it did not.
type Checked struct {
	// Whether the check passed.
	Success bool
	// The same, as the data of the answer.
	Data bool
	// Why it did not pass.
	Error any
	// The object of JSON as it was answered : a key the struct has no field for is read there.
	Raw M
}

// checkedOf is what the backend answered, as a Checked.
func checkedOf(value any) Checked {
	raw := AsM(value)
	var read Checked
	read.Success = raw.Bool("success")
	read.Data = raw.Bool("data")
	read.Error = raw["error"]
	read.Raw = raw
	return read
}

// MarshalJSON writes the object as it was answered.
func (r Checked) MarshalJSON() ([]byte, error) {
	return Marshal(r.Raw)
}

// RunCustomApiResponse is the whole answer of a custom API a test runs.
type RunCustomApiResponse struct {
	// What the API returned.
	Data any
	// The status code its code set.
	StatusCode int
	// The headers its code set.
	Headers M
	// The lines its code logged.
	Logs []string
	// The warnings its code added.
	Warnings []any
	// What its code left in `g.res.shared`.
	Shared any
	// The object of JSON as it was answered : a key the struct has no field for is read there.
	Raw M
}

// runCustomApiResponseOf is what the backend answered, as a RunCustomApiResponse.
func runCustomApiResponseOf(value any) RunCustomApiResponse {
	raw := AsM(value)
	var read RunCustomApiResponse
	read.Data = raw["data"]
	read.StatusCode = int(raw.Int("statusCode"))
	read.Headers = raw.Map("headers")
	read.Logs = asStrings(raw["logs"])
	read.Warnings = raw.List("warnings")
	read.Shared = raw["shared"]
	read.Raw = raw
	return read
}

// MarshalJSON writes the object as it was answered.
func (r RunCustomApiResponse) MarshalJSON() ([]byte, error) {
	return Marshal(r.Raw)
}

// MockCall is one call a mock answered, see `g.sys.test.calls()`.
type MockCall struct {
	// Id of the API, e.g. `SCHEMA_GET_ALL`.
	Method string
	// Its name in code, e.g. `g.sys.db.getAll`.
	Name string
	// The arguments of the call.
	Args []any
	// The object of JSON as it was answered : a key the struct has no field for is read there.
	Raw M
}

// mockCallOf is what the backend answered, as a MockCall.
func mockCallOf(value any) MockCall {
	raw := AsM(value)
	var read MockCall
	read.Method = raw.String("method")
	read.Name = raw.String("name")
	read.Args = raw.List("args")
	read.Raw = raw
	return read
}

// MarshalJSON writes the object as it was answered.
func (r MockCall) MarshalJSON() ([]byte, error) {
	return Marshal(r.Raw)
}

func checkedListOf(value any) []Checked {
	return listOf(value, checkedOf)
}

func indexInfoListListOf(value any) [][]IndexInfo {
	return listOf(value, indexInfoListOf)
}

func indexInfoListOf(value any) []IndexInfo {
	return listOf(value, indexInfoOf)
}

func indexOperationResultListOf(value any) []IndexOperationResult {
	return listOf(value, indexOperationResultOf)
}

func mockCallListOf(value any) []MockCall {
	return listOf(value, mockCallOf)
}

func recordedChangeResultListOf(value any) []RecordedChangeResult {
	return listOf(value, recordedChangeResultOf)
}

func responseErrorListListOf(value any) [][]ResponseError {
	return listOf(value, responseErrorListOf)
}

func responseErrorListOf(value any) []ResponseError {
	return listOf(value, responseErrorOf)
}

func tableMetaFieldListListOf(value any) [][]TableMetaField {
	return listOf(value, tableMetaFieldListOf)
}

func tableMetaFieldListOf(value any) []TableMetaField {
	return listOf(value, tableMetaFieldOf)
}

func tokenResponseListOf(value any) []TokenResponse {
	return listOf(value, tokenResponseOf)
}

// ───────────────────────────────────────── the request and the answer ─────────────────────────────────────────

// Headers is the request headers, names in lower case. A pre hook can change them for the rest of the call.
func (r *Request) Headers() M {
	return r.object("headers")
}

// SetHeaders sets `headers`.
func (r *Request) SetHeaders(headers M) {
	r.set("headers", headers)
}

// Params is the path parameters : instanceName, database, collection, id, primaryKey...
func (r *Request) Params() M {
	return r.object("params")
}

// SetParams sets `params`.
func (r *Request) SetParams(params M) {
	r.set("params", params)
}

// Query is the query parameters as an object. For the APIs of a table they are parsed already (find, select, sort,
// skip, limit, deep...), and a pre hook can change them : that is how row level security is done.
func (r *Request) Query() M {
	return r.object("query")
}

// SetQuery sets `query`.
func (r *Request) SetQuery(query M) {
	r.set("query", query)
}

// Body is the request body. A pre hook can change it.
func (r *Request) Body() M {
	return r.object("body")
}

// SetBody sets `body`.
func (r *Request) SetBody(body M) {
	r.set("body", body)
}

// EventData is the data of the event, in an event listener.
func (r *Request) EventData() any {
	return r.Get("eventData")
}

// SetEventData sets `eventData`.
func (r *Request) SetEventData(eventData any) {
	r.set("eventData", eventData)
}

// Auth is the opened tokens of the call : the API user, the person of a DB token generator, Google, AWS, Azure...
func (r *Request) Auth() M {
	return r.object("auth")
}

// SetAuth sets `auth`.
func (r *Request) SetAuth(auth M) {
	r.set("auth", auth)
}

// ReqInfo is which API runs : its url, category, method, id and name.
func (r *Request) ReqInfo() M {
	return r.object("reqInfo")
}

// SetReqInfo sets `reqInfo`.
func (r *Request) SetReqInfo(reqInfo M) {
	r.set("reqInfo", reqInfo)
}

// Scheduler is in a scheduler : this run among the runs of the same moment. A scheduler which runs on every server
// (or in every runner) starts several runs at once : `worker` and `workers` give each its share of the work. Not
// there in other code.
func (r *Request) Scheduler() M {
	return r.object("scheduler")
}

// SetScheduler sets `scheduler`.
func (r *Request) SetScheduler(scheduler M) {
	r.set("scheduler", scheduler)
}

// IsApiRequestFromUser is indicates whether the request originates from an actual end user. Will be `true` for
// direct user requests, `false` for internal code execution (e.g., custom API calls, AM UI operations).
func (r *Request) IsApiRequestFromUser() bool {
	return r.Bool("isApiRequestFromUser")
}

// SetIsApiRequestFromUser sets `isApiRequestFromUser`.
func (r *Request) SetIsApiRequestFromUser(isApiRequestFromUser bool) {
	r.set("isApiRequestFromUser", isApiRequestFromUser)
}

// RawBody is the body as it came, in Base64 : only for a custom API whose settings say `keepRawBody: true`.
func (r *Request) RawBody() string {
	return r.String("rawBody")
}

// SetRawBody sets `rawBody`.
func (r *Request) SetRawBody(rawBody string) {
	r.set("rawBody", rawBody)
}

// StatusCode is HTTP status code of the response, `201` or any other code (409...). Set by your code, it wins over
// the one of the API.
//
// Example : 200, 401, 500
func (r *Response) StatusCode() int {
	return int(r.Int("statusCode"))
}

// SetStatusCode sets `statusCode`.
func (r *Response) SetStatusCode(statusCode int) {
	r.set("statusCode", statusCode)
}

// ContentType is Content-Type of the response : `text/html`, or any other type ('text/csv'...) for a text output.
//
// Default : 'application/json'
func (r *Response) ContentType() string {
	return r.String("contentType")
}

// SetContentType sets `contentType`.
func (r *Response) SetContentType(contentType string) {
	r.set("contentType", contentType)
}

// Output is response data that will be sent to the client. This is the main payload of the API response.
func (r *Response) Output() any {
	return r.Get("output")
}

// SetOutput sets `output`.
func (r *Response) SetOutput(output any) {
	r.set("output", output)
}

// Shared is an object which travels with this request : what a pre hook puts in it, the API and the post hooks
// read.
func (r *Response) Shared() M {
	return r.object("shared")
}

// SetShared sets `shared`.
func (r *Response) SetShared(shared M) {
	r.set("shared", shared)
}

// Errors is array of error objects to be returned to the client. Populated when validation or processing errors
// occur.
func (r *Response) Errors() []ResponseError {
	return responseErrorListOf(r.Get("errors"))
}

// Warnings is array of warning objects to be returned to the client. Populated for non-critical issues that don't
// prevent operation completion.
func (r *Response) Warnings() []ResponseError {
	return responseErrorListOf(r.Get("warnings"))
}

// Headers is custom HTTP headers to include in the response.
func (r *Response) Headers() M {
	return r.object("headers")
}

// SetHeaders sets `headers`.
func (r *Response) SetHeaders(headers M) {
	r.set("headers", headers)
}

// ───────────────────────────────────────── the calls ─────────────────────────────────────────

// GetAll : rows of a table : the get all schema API. With find, sort, skip, limit, select, deep, getTotalCount.
func (m *Db) GetAll(query GetAll) ([]M, error) {
	answered, err := m.run.call("db.getAll", given(query))
	return read(answered, err, asRows)
}

// GetAllByStream : rows of a table one by one, without holding them all in memory : `each` gets each row as it is
// read. Ends when every row was given ; the errors of the API are its errors.
func (m *Db) GetAllByStream(query GetAll, each func(row M) error) error {
	return m.run.stream("db.getAllByStream", query, each)
}

// GetById : one row by its primary key, or by the column named in `primaryKey`. `null` when there is none.
func (m *Db) GetById(query GetById) (M, error) {
	answered, err := m.run.call("db.getById", given(query))
	return read(answered, err, asRow)
}

// SaveSingleOrMultiple : inserts one row (an object in `saveData`) or several (an array). The schema checks,
// converts and completes the values first (ids, defaults, encryption...) ; an error refuses the whole call. Returns
// the saved row, or the saved rows for an array. With `returnData: false` it returns `{ savedRowsCount }` only, and
// does not read the rows back.
func (m *Db) SaveSingleOrMultiple(query Save) (Saved, error) {
	answered, err := m.run.call("db.saveSingleOrMultiple", given(query))
	return read(answered, err, savedOf)
}

// MasterSave : saves a tree of related rows in one call : each object is inserted, or updated when it has its
// primary key ; nested objects go to their own tables (the relations of the schema) and arrays fill one-to-many
// relations. A failure reverts everything. Returns the saved row, or rows for an array, with the ids of the nested
// rows. With `returnData: false` it returns `{ savedRowsCount }` only.
func (m *Db) MasterSave(query Save) (Saved, error) {
	answered, err := m.run.call("db.masterSave", given(query))
	return read(answered, err, savedOf)
}

// ArrayOperations : MongoDB : changes array fields of every row `find` matches, one operation after the other :
// push, addToSet, pull, pullAll, pop, set. Returns one entry per operation : the rows `find` matches, with `_id`
// and the changed field.
func (m *Db) ArrayOperations(query ArrayOperations) ([][]M, error) {
	answered, err := m.run.call("db.arrayOperations", given(query))
	return read(answered, err, asRowLists)
}

// UpdateById : updates the row with this `id` : only the columns of `updateData` change. Returns the row after the
// change (`returnDocument: 'before'` : as it was), `null` when there is no such row (`throwErrorIfRecordNotFound` :
// a 404).
func (m *Db) UpdateById(query UpdateById) (M, error) {
	answered, err := m.run.call("db.updateById", given(query))
	return read(answered, err, asRow)
}

// UpdateMany : updates the columns of `updateData` in every row `find` matches. Returns `{ updatedRowsCount }`, the
// rows the database really changed. With `returnData: true` it returns `updatedRows` too : the rows `find` matched,
// as they are after the update.
func (m *Db) UpdateMany(query UpdateMany) (UpdateManyResult, error) {
	answered, err := m.run.call("db.updateMany", given(query))
	return read(answered, err, updateManyResultOf)
}

// ReplaceById : replaces the whole row with this `id` by `updateData`. Returns the new row, `null` when there is no
// such row.
func (m *Db) ReplaceById(query UpdateById) (M, error) {
	answered, err := m.run.call("db.replaceById", given(query))
	return read(answered, err, asRow)
}

// RemoveById : removes the row with this `id`. Returns the removed row, `null` when there was none.
func (m *Db) RemoveById(query RemoveById) (M, error) {
	answered, err := m.run.call("db.removeById", given(query))
	return read(answered, err, asRow)
}

// RemoveByQuery : removes every row `find` matches. Without `find`, or with `{}`, every row of the table goes.
// Returns `{ deletedRowsCount }`. With `returnData: true` it returns `{ deletedRows, deletedRowsCount, ids }` : the
// rows are read before they go, as they were.
func (m *Db) RemoveByQuery(query RemoveByQuery) (RemoveByQueryResult, error) {
	answered, err := m.run.call("db.removeByQuery", given(query))
	return read(answered, err, removeByQueryResultOf)
}

// Query : rows matching `find` : the query schema API, with sort, skip, limit, select, deep, groupBy (SQL),
// getTotalCount. `find` takes the MongoDB operators on every database, and dotted keys reach columns of related
// tables.
func (m *Db) Query(query Query) ([]M, error) {
	answered, err := m.run.call("db.query", given(query))
	return read(answered, err, asRows)
}

// QueryByStream : like query, the rows given one by one to `each`, without holding them all in memory. Ends when
// every row was given ; the errors of the API are its errors.
func (m *Db) QueryByStream(query Query, each func(row M) error) error {
	return m.run.stream("db.queryByStream", query, each)
}

// Aggregate : MongoDB : runs the aggregation pipeline `aggregateQuery` (an array of stages). Returns the documents
// of the last stage.
func (m *Db) Aggregate(query Aggregate) ([]M, error) {
	answered, err := m.run.call("db.aggregate", given(query))
	return read(answered, err, asRows)
}

// Count : counts the rows `find` matches. Without `find`, or with `{}`, the rows of the whole table.
func (m *Db) Count(query Count) (int, error) {
	answered, err := m.run.call("db.count", given(query))
	return read(answered, err, asInt)
}

// Distinct : the distinct values of a column, or the distinct combinations of several ("first_name,pincode"),
// sorted : an array of objects, `[{ pincode: 382345 }, { pincode: 382346 }]`. With a filter : distinctQuery.
func (m *Db) Distinct(query Distinct) ([]M, error) {
	answered, err := m.run.call("db.distinct", given(query))
	return read(answered, err, asRows)
}

// DistinctQuery : distinct with a `find` : the distinct values of the column(s) among the rows `find` matches.
func (m *Db) DistinctQuery(query Distinct) ([]M, error) {
	answered, err := m.run.call("db.distinctQuery", given(query))
	return read(answered, err, asRows)
}

// GetAll : rows of a table : the get all schema API. With find, sort, skip, limit, select, deep, getTotalCount.
//
// It gives the whole answer : `Success`, `StatusCode`, `Data`, `Errors`… The errors of the API are in it : the
// error it returns is nil for them.
func (m *DbFull) GetAll(query GetAll) (ApiResponse[[]M], error) {
	answered, err := m.run.full("db.getAll", given(query))
	if err != nil {
		return ApiResponse[[]M]{}, err
	}
	return apiResponseOf(answered, asRows), nil
}

// GetById : one row by its primary key, or by the column named in `primaryKey`. `null` when there is none.
//
// It gives the whole answer : `Success`, `StatusCode`, `Data`, `Errors`… The errors of the API are in it : the
// error it returns is nil for them.
func (m *DbFull) GetById(query GetById) (ApiResponse[M], error) {
	answered, err := m.run.full("db.getById", given(query))
	if err != nil {
		return ApiResponse[M]{}, err
	}
	return apiResponseOf(answered, asRow), nil
}

// SaveSingleOrMultiple : inserts one row (an object in `saveData`) or several (an array). The schema checks,
// converts and completes the values first (ids, defaults, encryption...) ; an error refuses the whole call. Returns
// the saved row, or the saved rows for an array. With `returnData: false` it returns `{ savedRowsCount }` only, and
// does not read the rows back.
//
// It gives the whole answer : `Success`, `StatusCode`, `Data`, `Errors`… The errors of the API are in it : the
// error it returns is nil for them.
func (m *DbFull) SaveSingleOrMultiple(query Save) (ApiResponse[Saved], error) {
	answered, err := m.run.full("db.saveSingleOrMultiple", given(query))
	if err != nil {
		return ApiResponse[Saved]{}, err
	}
	return apiResponseOf(answered, savedOf), nil
}

// MasterSave : saves a tree of related rows in one call : each object is inserted, or updated when it has its
// primary key ; nested objects go to their own tables (the relations of the schema) and arrays fill one-to-many
// relations. A failure reverts everything. Returns the saved row, or rows for an array, with the ids of the nested
// rows. With `returnData: false` it returns `{ savedRowsCount }` only.
//
// It gives the whole answer : `Success`, `StatusCode`, `Data`, `Errors`… The errors of the API are in it : the
// error it returns is nil for them.
func (m *DbFull) MasterSave(query Save) (ApiResponse[Saved], error) {
	answered, err := m.run.full("db.masterSave", given(query))
	if err != nil {
		return ApiResponse[Saved]{}, err
	}
	return apiResponseOf(answered, savedOf), nil
}

// ArrayOperations : MongoDB : changes array fields of every row `find` matches, one operation after the other :
// push, addToSet, pull, pullAll, pop, set. Returns one entry per operation : the rows `find` matches, with `_id`
// and the changed field.
//
// It gives the whole answer : `Success`, `StatusCode`, `Data`, `Errors`… The errors of the API are in it : the
// error it returns is nil for them.
func (m *DbFull) ArrayOperations(query ArrayOperations) (ApiResponse[[][]M], error) {
	answered, err := m.run.full("db.arrayOperations", given(query))
	if err != nil {
		return ApiResponse[[][]M]{}, err
	}
	return apiResponseOf(answered, asRowLists), nil
}

// UpdateById : updates the row with this `id` : only the columns of `updateData` change. Returns the row after the
// change (`returnDocument: 'before'` : as it was), `null` when there is no such row (`throwErrorIfRecordNotFound` :
// a 404).
//
// It gives the whole answer : `Success`, `StatusCode`, `Data`, `Errors`… The errors of the API are in it : the
// error it returns is nil for them.
func (m *DbFull) UpdateById(query UpdateById) (ApiResponse[M], error) {
	answered, err := m.run.full("db.updateById", given(query))
	if err != nil {
		return ApiResponse[M]{}, err
	}
	return apiResponseOf(answered, asRow), nil
}

// UpdateMany : updates the columns of `updateData` in every row `find` matches. Returns `{ updatedRowsCount }`, the
// rows the database really changed. With `returnData: true` it returns `updatedRows` too : the rows `find` matched,
// as they are after the update.
//
// It gives the whole answer : `Success`, `StatusCode`, `Data`, `Errors`… The errors of the API are in it : the
// error it returns is nil for them.
func (m *DbFull) UpdateMany(query UpdateMany) (ApiResponse[UpdateManyResult], error) {
	answered, err := m.run.full("db.updateMany", given(query))
	if err != nil {
		return ApiResponse[UpdateManyResult]{}, err
	}
	return apiResponseOf(answered, updateManyResultOf), nil
}

// ReplaceById : replaces the whole row with this `id` by `updateData`. Returns the new row, `null` when there is no
// such row.
//
// It gives the whole answer : `Success`, `StatusCode`, `Data`, `Errors`… The errors of the API are in it : the
// error it returns is nil for them.
func (m *DbFull) ReplaceById(query UpdateById) (ApiResponse[M], error) {
	answered, err := m.run.full("db.replaceById", given(query))
	if err != nil {
		return ApiResponse[M]{}, err
	}
	return apiResponseOf(answered, asRow), nil
}

// RemoveById : removes the row with this `id`. Returns the removed row, `null` when there was none.
//
// It gives the whole answer : `Success`, `StatusCode`, `Data`, `Errors`… The errors of the API are in it : the
// error it returns is nil for them.
func (m *DbFull) RemoveById(query RemoveById) (ApiResponse[M], error) {
	answered, err := m.run.full("db.removeById", given(query))
	if err != nil {
		return ApiResponse[M]{}, err
	}
	return apiResponseOf(answered, asRow), nil
}

// RemoveByQuery : removes every row `find` matches. Without `find`, or with `{}`, every row of the table goes.
// Returns `{ deletedRowsCount }`. With `returnData: true` it returns `{ deletedRows, deletedRowsCount, ids }` : the
// rows are read before they go, as they were.
//
// It gives the whole answer : `Success`, `StatusCode`, `Data`, `Errors`… The errors of the API are in it : the
// error it returns is nil for them.
func (m *DbFull) RemoveByQuery(query RemoveByQuery) (ApiResponse[RemoveByQueryResult], error) {
	answered, err := m.run.full("db.removeByQuery", given(query))
	if err != nil {
		return ApiResponse[RemoveByQueryResult]{}, err
	}
	return apiResponseOf(answered, removeByQueryResultOf), nil
}

// Query : rows matching `find` : the query schema API, with sort, skip, limit, select, deep, groupBy (SQL),
// getTotalCount. `find` takes the MongoDB operators on every database, and dotted keys reach columns of related
// tables.
//
// It gives the whole answer : `Success`, `StatusCode`, `Data`, `Errors`… The errors of the API are in it : the
// error it returns is nil for them.
func (m *DbFull) Query(query Query) (ApiResponse[[]M], error) {
	answered, err := m.run.full("db.query", given(query))
	if err != nil {
		return ApiResponse[[]M]{}, err
	}
	return apiResponseOf(answered, asRows), nil
}

// Aggregate : MongoDB : runs the aggregation pipeline `aggregateQuery` (an array of stages). Returns the documents
// of the last stage.
//
// It gives the whole answer : `Success`, `StatusCode`, `Data`, `Errors`… The errors of the API are in it : the
// error it returns is nil for them.
func (m *DbFull) Aggregate(query Aggregate) (ApiResponse[[]M], error) {
	answered, err := m.run.full("db.aggregate", given(query))
	if err != nil {
		return ApiResponse[[]M]{}, err
	}
	return apiResponseOf(answered, asRows), nil
}

// Count : counts the rows `find` matches. Without `find`, or with `{}`, the rows of the whole table.
//
// It gives the whole answer : `Success`, `StatusCode`, `Data`, `Errors`… The errors of the API are in it : the
// error it returns is nil for them.
func (m *DbFull) Count(query Count) (ApiResponse[int], error) {
	answered, err := m.run.full("db.count", given(query))
	if err != nil {
		return ApiResponse[int]{}, err
	}
	return apiResponseOf(answered, asInt), nil
}

// Distinct : the distinct values of a column, or the distinct combinations of several ("first_name,pincode"),
// sorted : an array of objects, `[{ pincode: 382345 }, { pincode: 382346 }]`. With a filter : distinctQuery.
//
// It gives the whole answer : `Success`, `StatusCode`, `Data`, `Errors`… The errors of the API are in it : the
// error it returns is nil for them.
func (m *DbFull) Distinct(query Distinct) (ApiResponse[[]M], error) {
	answered, err := m.run.full("db.distinct", given(query))
	if err != nil {
		return ApiResponse[[]M]{}, err
	}
	return apiResponseOf(answered, asRows), nil
}

// DistinctQuery : distinct with a `find` : the distinct values of the column(s) among the rows `find` matches.
//
// It gives the whole answer : `Success`, `StatusCode`, `Data`, `Errors`… The errors of the API are in it : the
// error it returns is nil for them.
func (m *DbFull) DistinctQuery(query Distinct) (ApiResponse[[]M], error) {
	answered, err := m.run.full("db.distinctQuery", given(query))
	if err != nil {
		return ApiResponse[[]M]{}, err
	}
	return apiResponseOf(answered, asRows), nil
}

// GetAllGen : getAll without schema : rows of a table, with find, sort, skip, limit, select, deep, getTotalCount.
func (m *Gen) GetAllGen(query GetAll) ([]M, error) {
	answered, err := m.run.call("db.gen.getAllGen", given(query))
	return read(answered, err, asRows)
}

// GetAllByStreamGen : getAllByStream without schema : the rows given one by one to `each`.
func (m *Gen) GetAllByStreamGen(query GetAll, each func(row M) error) error {
	return m.run.stream("db.gen.getAllByStreamGen", query, each)
}

// GetByIdGen : getById without schema : one row by its primary key, `null` when there is none.
func (m *Gen) GetByIdGen(query GetById) (M, error) {
	answered, err := m.run.call("db.gen.getByIdGen", given(query))
	return read(answered, err, asRow)
}

// SaveSingleOrMultipleGen : saveSingleOrMultiple without schema : inserts `saveData` as it is, one object or an
// array, and answers what the database gives for it : on PostgreSQL the saved rows, a list even for one row. With
// `returnData: false` it returns `{ savedRowsCount }` only.
func (m *Gen) SaveSingleOrMultipleGen(query Save) (Saved, error) {
	answered, err := m.run.call("db.gen.saveSingleOrMultipleGen", given(query))
	return read(answered, err, savedOf)
}

// MasterSaveGen : masterSave without schema : the rows are inserted as saveSingleOrMultipleGen inserts them, with
// the same answer. With `returnData: false` it returns `{ savedRowsCount }` only.
func (m *Gen) MasterSaveGen(query Save) (Saved, error) {
	answered, err := m.run.call("db.gen.masterSaveGen", given(query))
	return read(answered, err, savedOf)
}

// ArrayOperationsGen : arrayOperations without schema (MongoDB) : one entry per operation, the matched rows with
// `_id` and the changed field.
func (m *Gen) ArrayOperationsGen(query ArrayOperations) ([][]M, error) {
	answered, err := m.run.call("db.gen.arrayOperationsGen", given(query))
	return read(answered, err, asRowLists)
}

// UpdateByIdGen : updateById without schema : the columns of `updateData` of the row with this `id`. Returns the
// row, `null` when there is none.
func (m *Gen) UpdateByIdGen(query UpdateById) (M, error) {
	answered, err := m.run.call("db.gen.updateByIdGen", given(query))
	return read(answered, err, asRow)
}

// UpdateManyGen : updateMany without schema : the columns of `updateData` in every row `find` matches. Returns `{
// updatedRowsCount }`, and `updatedRows` with `returnData: true`.
func (m *Gen) UpdateManyGen(query UpdateMany) (UpdateManyResult, error) {
	answered, err := m.run.call("db.gen.updateManyGen", given(query))
	return read(answered, err, updateManyResultOf)
}

// ReplaceByIdGen : replaceById without schema : the whole row with this `id` becomes `updateData`.
func (m *Gen) ReplaceByIdGen(query UpdateById) (M, error) {
	answered, err := m.run.call("db.gen.replaceByIdGen", given(query))
	return read(answered, err, asRow)
}

// RemoveByIdGen : removeById without schema : returns the removed row, `null` when there was none.
func (m *Gen) RemoveByIdGen(query RemoveById) (M, error) {
	answered, err := m.run.call("db.gen.removeByIdGen", given(query))
	return read(answered, err, asRow)
}

// RemoveByQueryGen : removeByQuery without schema : removes every row `find` matches (without `find`, every row).
// Returns `{ deletedRowsCount }`, and `{ deletedRows, deletedRowsCount, ids }` with `returnData: true`.
func (m *Gen) RemoveByQueryGen(query RemoveByQuery) (RemoveByQueryResult, error) {
	answered, err := m.run.call("db.gen.removeByQueryGen", given(query))
	return read(answered, err, removeByQueryResultOf)
}

// QueryGen : query without schema : rows matching `find`, with sort, skip, limit, select, deep, groupBy,
// getTotalCount.
func (m *Gen) QueryGen(query Query) ([]M, error) {
	answered, err := m.run.call("db.gen.queryGen", given(query))
	return read(answered, err, asRows)
}

// QueryByStreamGen : queryByStream without schema : the rows given one by one to `each`.
func (m *Gen) QueryByStreamGen(query Query, each func(row M) error) error {
	return m.run.stream("db.gen.queryByStreamGen", query, each)
}

// AggregateGen : aggregate without schema (MongoDB) : the documents of the last stage of `aggregateQuery`.
func (m *Gen) AggregateGen(query Aggregate) ([]M, error) {
	answered, err := m.run.call("db.gen.aggregateGen", given(query))
	return read(answered, err, asRows)
}

// CountGen : count without schema : the rows `find` matches (without `find`, the whole table).
func (m *Gen) CountGen(query Count) (int, error) {
	answered, err := m.run.call("db.gen.countGen", given(query))
	return read(answered, err, asInt)
}

// DistinctGen : distinct without schema : the distinct values of a column, or combinations of several, as objects.
func (m *Gen) DistinctGen(query Distinct) ([]M, error) {
	answered, err := m.run.call("db.gen.distinctGen", given(query))
	return read(answered, err, asRows)
}

// DistinctQueryGen : distinctQuery without schema : the distinct values among the rows `find` matches.
func (m *Gen) DistinctQueryGen(query Distinct) ([]M, error) {
	answered, err := m.run.call("db.gen.distinctQueryGen", given(query))
	return read(answered, err, asRows)
}

// GetAllGen : getAll without schema : rows of a table, with find, sort, skip, limit, select, deep, getTotalCount.
//
// It gives the whole answer : `Success`, `StatusCode`, `Data`, `Errors`… The errors of the API are in it : the
// error it returns is nil for them.
func (m *GenFull) GetAllGen(query GetAll) (ApiResponse[[]M], error) {
	answered, err := m.run.full("db.gen.getAllGen", given(query))
	if err != nil {
		return ApiResponse[[]M]{}, err
	}
	return apiResponseOf(answered, asRows), nil
}

// GetByIdGen : getById without schema : one row by its primary key, `null` when there is none.
//
// It gives the whole answer : `Success`, `StatusCode`, `Data`, `Errors`… The errors of the API are in it : the
// error it returns is nil for them.
func (m *GenFull) GetByIdGen(query GetById) (ApiResponse[M], error) {
	answered, err := m.run.full("db.gen.getByIdGen", given(query))
	if err != nil {
		return ApiResponse[M]{}, err
	}
	return apiResponseOf(answered, asRow), nil
}

// SaveSingleOrMultipleGen : saveSingleOrMultiple without schema : inserts `saveData` as it is, one object or an
// array, and answers what the database gives for it : on PostgreSQL the saved rows, a list even for one row. With
// `returnData: false` it returns `{ savedRowsCount }` only.
//
// It gives the whole answer : `Success`, `StatusCode`, `Data`, `Errors`… The errors of the API are in it : the
// error it returns is nil for them.
func (m *GenFull) SaveSingleOrMultipleGen(query Save) (ApiResponse[Saved], error) {
	answered, err := m.run.full("db.gen.saveSingleOrMultipleGen", given(query))
	if err != nil {
		return ApiResponse[Saved]{}, err
	}
	return apiResponseOf(answered, savedOf), nil
}

// MasterSaveGen : masterSave without schema : the rows are inserted as saveSingleOrMultipleGen inserts them, with
// the same answer. With `returnData: false` it returns `{ savedRowsCount }` only.
//
// It gives the whole answer : `Success`, `StatusCode`, `Data`, `Errors`… The errors of the API are in it : the
// error it returns is nil for them.
func (m *GenFull) MasterSaveGen(query Save) (ApiResponse[Saved], error) {
	answered, err := m.run.full("db.gen.masterSaveGen", given(query))
	if err != nil {
		return ApiResponse[Saved]{}, err
	}
	return apiResponseOf(answered, savedOf), nil
}

// ArrayOperationsGen : arrayOperations without schema (MongoDB) : one entry per operation, the matched rows with
// `_id` and the changed field.
//
// It gives the whole answer : `Success`, `StatusCode`, `Data`, `Errors`… The errors of the API are in it : the
// error it returns is nil for them.
func (m *GenFull) ArrayOperationsGen(query ArrayOperations) (ApiResponse[[][]M], error) {
	answered, err := m.run.full("db.gen.arrayOperationsGen", given(query))
	if err != nil {
		return ApiResponse[[][]M]{}, err
	}
	return apiResponseOf(answered, asRowLists), nil
}

// UpdateByIdGen : updateById without schema : the columns of `updateData` of the row with this `id`. Returns the
// row, `null` when there is none.
//
// It gives the whole answer : `Success`, `StatusCode`, `Data`, `Errors`… The errors of the API are in it : the
// error it returns is nil for them.
func (m *GenFull) UpdateByIdGen(query UpdateById) (ApiResponse[M], error) {
	answered, err := m.run.full("db.gen.updateByIdGen", given(query))
	if err != nil {
		return ApiResponse[M]{}, err
	}
	return apiResponseOf(answered, asRow), nil
}

// UpdateManyGen : updateMany without schema : the columns of `updateData` in every row `find` matches. Returns `{
// updatedRowsCount }`, and `updatedRows` with `returnData: true`.
//
// It gives the whole answer : `Success`, `StatusCode`, `Data`, `Errors`… The errors of the API are in it : the
// error it returns is nil for them.
func (m *GenFull) UpdateManyGen(query UpdateMany) (ApiResponse[UpdateManyResult], error) {
	answered, err := m.run.full("db.gen.updateManyGen", given(query))
	if err != nil {
		return ApiResponse[UpdateManyResult]{}, err
	}
	return apiResponseOf(answered, updateManyResultOf), nil
}

// ReplaceByIdGen : replaceById without schema : the whole row with this `id` becomes `updateData`.
//
// It gives the whole answer : `Success`, `StatusCode`, `Data`, `Errors`… The errors of the API are in it : the
// error it returns is nil for them.
func (m *GenFull) ReplaceByIdGen(query UpdateById) (ApiResponse[M], error) {
	answered, err := m.run.full("db.gen.replaceByIdGen", given(query))
	if err != nil {
		return ApiResponse[M]{}, err
	}
	return apiResponseOf(answered, asRow), nil
}

// RemoveByIdGen : removeById without schema : returns the removed row, `null` when there was none.
//
// It gives the whole answer : `Success`, `StatusCode`, `Data`, `Errors`… The errors of the API are in it : the
// error it returns is nil for them.
func (m *GenFull) RemoveByIdGen(query RemoveById) (ApiResponse[M], error) {
	answered, err := m.run.full("db.gen.removeByIdGen", given(query))
	if err != nil {
		return ApiResponse[M]{}, err
	}
	return apiResponseOf(answered, asRow), nil
}

// RemoveByQueryGen : removeByQuery without schema : removes every row `find` matches (without `find`, every row).
// Returns `{ deletedRowsCount }`, and `{ deletedRows, deletedRowsCount, ids }` with `returnData: true`.
//
// It gives the whole answer : `Success`, `StatusCode`, `Data`, `Errors`… The errors of the API are in it : the
// error it returns is nil for them.
func (m *GenFull) RemoveByQueryGen(query RemoveByQuery) (ApiResponse[RemoveByQueryResult], error) {
	answered, err := m.run.full("db.gen.removeByQueryGen", given(query))
	if err != nil {
		return ApiResponse[RemoveByQueryResult]{}, err
	}
	return apiResponseOf(answered, removeByQueryResultOf), nil
}

// QueryGen : query without schema : rows matching `find`, with sort, skip, limit, select, deep, groupBy,
// getTotalCount.
//
// It gives the whole answer : `Success`, `StatusCode`, `Data`, `Errors`… The errors of the API are in it : the
// error it returns is nil for them.
func (m *GenFull) QueryGen(query Query) (ApiResponse[[]M], error) {
	answered, err := m.run.full("db.gen.queryGen", given(query))
	if err != nil {
		return ApiResponse[[]M]{}, err
	}
	return apiResponseOf(answered, asRows), nil
}

// AggregateGen : aggregate without schema (MongoDB) : the documents of the last stage of `aggregateQuery`.
//
// It gives the whole answer : `Success`, `StatusCode`, `Data`, `Errors`… The errors of the API are in it : the
// error it returns is nil for them.
func (m *GenFull) AggregateGen(query Aggregate) (ApiResponse[[]M], error) {
	answered, err := m.run.full("db.gen.aggregateGen", given(query))
	if err != nil {
		return ApiResponse[[]M]{}, err
	}
	return apiResponseOf(answered, asRows), nil
}

// CountGen : count without schema : the rows `find` matches (without `find`, the whole table).
//
// It gives the whole answer : `Success`, `StatusCode`, `Data`, `Errors`… The errors of the API are in it : the
// error it returns is nil for them.
func (m *GenFull) CountGen(query Count) (ApiResponse[int], error) {
	answered, err := m.run.full("db.gen.countGen", given(query))
	if err != nil {
		return ApiResponse[int]{}, err
	}
	return apiResponseOf(answered, asInt), nil
}

// DistinctGen : distinct without schema : the distinct values of a column, or combinations of several, as objects.
//
// It gives the whole answer : `Success`, `StatusCode`, `Data`, `Errors`… The errors of the API are in it : the
// error it returns is nil for them.
func (m *GenFull) DistinctGen(query Distinct) (ApiResponse[[]M], error) {
	answered, err := m.run.full("db.gen.distinctGen", given(query))
	if err != nil {
		return ApiResponse[[]M]{}, err
	}
	return apiResponseOf(answered, asRows), nil
}

// DistinctQueryGen : distinctQuery without schema : the distinct values among the rows `find` matches.
//
// It gives the whole answer : `Success`, `StatusCode`, `Data`, `Errors`… The errors of the API are in it : the
// error it returns is nil for them.
func (m *GenFull) DistinctQueryGen(query Distinct) (ApiResponse[[]M], error) {
	answered, err := m.run.full("db.gen.distinctQueryGen", given(query))
	if err != nil {
		return ApiResponse[[]M]{}, err
	}
	return apiResponseOf(answered, asRows), nil
}

// Encrypt : encrypts any value (serialized first, so decrypt gives the same type back) with
// `common.encryptionAlgorithmFETransfer` and `common.secretFETransfer` of your secret (the keys an app can decrypt
// with), or with the `algorithm` and `pass` given. Returns the encrypted text.
func (m *System) Encrypt(data any) (string, error) {
	answered, err := m.run.call("system.encrypt", given(data))
	return read(answered, err, asString)
}

// EncryptWith : encrypt with the algorithm and the key given, in place of the ones of your secret : `AES`, `RC4` or
// `TRIPLEDES`.
func (m *System) EncryptWith(data any, algorithm string, pass ...string) (string, error) {
	answered, err := m.run.call("system.encrypt", given(data, algorithm, first(pass)))
	return read(answered, err, asString)
}

// Decrypt : decrypts a text of encrypt, with the same algorithm and key : the value comes back with its type (an
// object for an object). `null` when the text does not decrypt with the key.
func (m *System) Decrypt(data string) (any, error) {
	answered, err := m.run.call("system.decrypt", given(data))
	return read(answered, err, asAny)
}

// DecryptWith : decrypt with the algorithm and the key given, in place of the ones of your secret.
func (m *System) DecryptWith(data string, algorithm string, pass ...string) (any, error) {
	answered, err := m.run.call("system.decrypt", given(data, algorithm, first(pass)))
	return read(answered, err, asAny)
}

// Hash : hashes any value (SHA256, with `common.nonce` of your secret, else `common.secret`) : the same value
// always gives the same hex string, the one a field with `conversions: { hashing: true }` stores. Compare hashes,
// not values.
func (m *System) Hash(data any) (string, error) {
	answered, err := m.run.call("system.hash", given(data))
	return read(answered, err, asString)
}

// GetSecret : reads your secret : `name` is a path with dots ('stripe.apiKey', 'common.connectionString.mysql_8'),
// a path to an object gives the object, and an array of paths gives an array of values. `fromSecretName` reads
// another secret of your account than the default one. A name your default secret has no value for is read from the
// environment : the variables the server lists in `am__secretsFromEnvironment`, and for a project moved from
// Supabase the secrets of its Edge Functions. The page Secrets shows them as read-only cards.
func (m *System) GetSecret(name string, fromSecretName ...string) (any, error) {
	answered, err := m.run.call("system.getSecret", given(name, first(fromSecretName)))
	return read(answered, err, asAny)
}

// GetSecrets : getSecret for several paths : their values, in the same order.
func (m *System) GetSecrets(names []string, fromSecretName ...string) ([]any, error) {
	answered, err := m.run.call("system.getSecret", given(names, first(fromSecretName)))
	return read(answered, err, asList)
}

// CallExternalApi : calls an HTTP API from the server : `{ url, method, headers, queryParams, body, timeout }`.
// Returns its answer `{ statusCode, ok, headers, body }`, the body parsed when it is JSON. `bodyType` sends a form,
// files or bytes, `auth` says who asks, `responseType` and `download` say how the answer is given,
// `followRedirects`, `retry`, `throwOnError` and `allowFailure` what happens on the way.
func (m *System) CallExternalApi(data CallExternalApi) (ExternalApiResponse, error) {
	answered, err := m.run.call("system.callExternalApi", given(data))
	return read(answered, err, externalApiResponseOf)
}

// CallExternalApis : several calls : a list runs them one after the other, `{ type: 'parallel', data: [...] }` at
// once, and groups nest. `id` names a call, `preProcess` and `postProcess` copy values between calls. Gives a list
// of answers, nested like the calls.
func (m *System) CallExternalApis(data any) ([]any, error) {
	answered, err := m.run.call("system.callExternalApi", given(data))
	return read(answered, err, asList)
}

// GetToken : A token : of an API user (`{ u, p }`, without name), of a person with the `name` of a DB token
// generator (`{ name, u, p }`), or a new one from a `refresh_token`. Returns `{ token, refresh_token, expires_in
// }`.
func (m *System) GetToken(data GetToken) (TokenResponse, error) {
	answered, err := m.run.call("system.getToken", given(data))
	return read(answered, err, tokenResponseOf)
}

// GetTokens : several tokens in one call : the answers in the same order.
func (m *System) GetTokens(data []GetToken) ([]TokenResponse, error) {
	answered, err := m.run.call("system.getToken", given(data))
	return read(answered, err, tokenResponseListOf)
}

// ExecuteQuery : runs a query of your own on an instance : SQL text on SQL databases, a command object on MongoDB
// (`{ dbStats: 1 }`). Returns what the driver returns, the rows for a SELECT. `database` : required on MongoDB and
// PostgreSQL.
func (m *System) ExecuteQuery(query ExecuteQuery) (any, error) {
	answered, err := m.run.call("system.executeQuery", given(query))
	return read(answered, err, asAny)
}

// GetTableMeta : the columns of a table as the database sees them : name, path, type... On MongoDB, sampled from
// the documents. Handy in a migration which adds a column once.
func (m *System) GetTableMeta(data GetTableMeta) ([]TableMetaField, error) {
	answered, err := m.run.call("system.getTableMeta", given(data))
	return read(answered, err, tableMetaFieldListOf)
}

// GetTableMetas : getTableMeta for several tables : one list of columns per table, in the same order.
func (m *System) GetTableMetas(data []GetTableMeta) ([][]TableMetaField, error) {
	answered, err := m.run.call("system.getTableMeta", given(data))
	return read(answered, err, tableMetaFieldListListOf)
}

// CreateIndexes : creates indexes on your tables and collections, on any of your databases, in one call. With
// ifNotExists (the default) an index that is there already, by name or by the same fields, is reported as EXISTS
// and left alone, so the call can run again and again : a migration script can rely on it.
func (m *System) CreateIndexes(data CreateIndexes) ([]IndexOperationResult, error) {
	answered, err := m.run.call("system.createIndexes", given(data))
	return read(answered, err, indexOperationResultListOf)
}

// DropIndexes : drops indexes by name. With ifExists (the default) a missing index is reported as NOT_FOUND, not as
// an error.
func (m *System) DropIndexes(data DropIndexes) ([]IndexOperationResult, error) {
	answered, err := m.run.call("system.dropIndexes", given(data))
	return read(answered, err, indexOperationResultListOf)
}

// DropIndexesOfMany : dropIndexes for several tables in one call.
func (m *System) DropIndexesOfMany(data []DropIndexes) ([]IndexOperationResult, error) {
	answered, err := m.run.call("system.dropIndexes", given(data))
	return read(answered, err, indexOperationResultListOf)
}

// GetIndexes : the indexes of a table or collection : name, fields with their order, unique.
func (m *System) GetIndexes(data GetIndexes) ([]IndexInfo, error) {
	answered, err := m.run.call("system.getIndexes", given(data))
	return read(answered, err, indexInfoListOf)
}

// GetIndexesOfMany : the indexes of several tables : one list per table, in the same order.
func (m *System) GetIndexesOfMany(data []GetIndexes) ([][]IndexInfo, error) {
	answered, err := m.run.call("system.getIndexes", given(data))
	return read(answered, err, indexInfoListListOf)
}

// ApplyRecordedChanges : makes the changes the panel recorded into a migration script, in order, and is safe to run
// again and again : what a change makes and is there already is left as it is (ALREADY_APPLIED), what it made
// before and is missing (a table removed by hand) is made again (APPLIED), the rest runs once per server. The first
// which fails throws. Any code can call it : a migration script, a custom API, a scheduler, code sent from the API
// Testing page.
func (m *System) ApplyRecordedChanges(data ApplyRecordedChanges) ([]RecordedChangeResult, error) {
	answered, err := m.run.call("system.applyRecordedChanges", given(data))
	return read(answered, err, recordedChangeResultListOf)
}

// GetLock : takes a lock shared by every run of your code, on every server and in every runner : one run at a time
// does what it guards (or `maxHolders` runs). Give a name, or `{ name, ttlSeconds, waitSeconds, tries,
// retryDelayMs, maxHolders }`. While others hold it the answer is `acquired: false` at once, unless the call waits
// for it. The lock frees itself after ttlSeconds (60 by default) : a run which crashes never blocks the others.
// Code only : no system API answers it over HTTP.
func (m *System) GetLock(data GetLock) (Lock, error) {
	answered, err := m.run.call("system.getLock", given(data))
	return read(answered, err, lockOf)
}

// ReleaseLock : releases a lock getLock gave you : a run which waits for it gets it at once. `true` when your code
// held it until now, `false` when its hold had ended (its ttlSeconds were over : others may have held it
// meanwhile). Give the lock, or its token ; a lock which was not taken releases nothing (`false`). Code only, as
// getLock.
func (m *System) ReleaseLock(token string) (bool, error) {
	answered, err := m.run.call("system.releaseLock", given(token))
	return read(answered, err, asBool)
}

// VerifySignature : whether what a caller sent was signed with a secret only you two know : the webhooks of Stripe,
// GitHub, Shopify. The comparison takes as long for a wrong signature as for a right one, so nobody finds the right
// one by its time. `true` or `false`, never an error for a wrong signature. Without `payload` the `signature` is
// compared with the secret itself : a shared key. Code only : no system API answers it over HTTP.
func (m *System) VerifySignature(data VerifySignature) (bool, error) {
	answered, err := m.run.call("system.verifySignature", given(data))
	return read(answered, err, asBool)
}

// EmitEvent : emits an event of your account : its listeners run with `eventData` (their `g.req.eventData`), every
// one of them or only the ones named in `executeListeners`. Returns the event with `outputArr`, what each listener
// returned.
func (m *System) EmitEvent(eventName string, eventData any, executeListeners ...string) (EmittedEvent, error) {
	answered, err := m.run.call("system.emitEvent", given(eventName, eventData, listed(executeListeners)))
	return read(answered, err, emittedEventOf)
}

// EmitEventWS : sends `eventData` to the clients subscribed to this WebSocket event of your account. Returns how
// many subscriptions it reached.
func (m *System) EmitEventWS(eventName string, eventData ...any) (int, error) {
	answered, err := m.run.call("system.emitEventWS", given(eventName, first(eventData)))
	return read(answered, err, asInt)
}

// IsValidDataForTable : runs the schema of a table on `data` without writing anything : the errors a save would
// give (`sendingTo: 'UPDATE'` : an update by id, only the fields present are checked). `[]` when the data is fine ;
// an array of data gives one list per object.
func (m *System) IsValidDataForTable(data IsValidDataForTable) ([]ResponseError, error) {
	answered, err := m.run.call("system.isValidDataForTable", given(data))
	return read(answered, err, responseErrorListOf)
}

// IsValidDataForTables : several checks : one list of errors per item, in the same order.
func (m *System) IsValidDataForTables(data []IsValidDataForTable) ([][]ResponseError, error) {
	answered, err := m.run.call("system.isValidDataForTable", given(data))
	return read(answered, err, responseErrorListListOf)
}

// IsValidDataForCustomAPI : checks `data` against the body (`type: 'BODY'`) or query params (`'QUERY_PARAMS'`)
// schema of a custom API, without calling it. `[]` when fine.
func (m *System) IsValidDataForCustomAPI(data IsValidDataForCustomAPI) ([]ResponseError, error) {
	answered, err := m.run.call("system.isValidDataForCustomAPI", given(data))
	return read(answered, err, responseErrorListOf)
}

// IsValidDataForCustomAPIs : several checks : one list of errors per item, in the same order.
func (m *System) IsValidDataForCustomAPIs(data []IsValidDataForCustomAPI) ([][]ResponseError, error) {
	answered, err := m.run.call("system.isValidDataForCustomAPI", given(data))
	return read(answered, err, responseErrorListListOf)
}

// IsValidConnectionString : opens a connection with this connection string and closes it : `{ success: true, data:
// true }` when the database answers, else `{ success: false, data: false, error }`. An array gives an array.
func (m *System) IsValidConnectionString(data IsValidConnectionString) (Checked, error) {
	answered, err := m.run.call("system.isValidConnectionString", given(data))
	return read(answered, err, checkedOf)
}

// IsValidConnectionStrings : isValidConnectionString for several connection strings : one answer per item, in the
// same order.
func (m *System) IsValidConnectionStrings(data []IsValidConnectionString) ([]Checked, error) {
	answered, err := m.run.call("system.isValidConnectionString", given(data))
	return read(answered, err, checkedListOf)
}

// Encrypt : encrypts any value (serialized first, so decrypt gives the same type back) with
// `common.encryptionAlgorithmFETransfer` and `common.secretFETransfer` of your secret (the keys an app can decrypt
// with), or with the `algorithm` and `pass` given. Returns the encrypted text.
//
// It gives the whole answer : `Success`, `StatusCode`, `Data`, `Errors`… The errors of the API are in it : the
// error it returns is nil for them.
func (m *SystemFull) Encrypt(data any) (ApiResponse[string], error) {
	answered, err := m.run.full("system.encrypt", given(data))
	if err != nil {
		return ApiResponse[string]{}, err
	}
	return apiResponseOf(answered, asString), nil
}

// EncryptWith : encrypt with the algorithm and the key given, in place of the ones of your secret : `AES`, `RC4` or
// `TRIPLEDES`.
//
// It gives the whole answer : `Success`, `StatusCode`, `Data`, `Errors`… The errors of the API are in it : the
// error it returns is nil for them.
func (m *SystemFull) EncryptWith(data any, algorithm string, pass ...string) (ApiResponse[string], error) {
	answered, err := m.run.full("system.encrypt", given(data, algorithm, first(pass)))
	if err != nil {
		return ApiResponse[string]{}, err
	}
	return apiResponseOf(answered, asString), nil
}

// Decrypt : decrypts a text of encrypt, with the same algorithm and key : the value comes back with its type (an
// object for an object). `null` when the text does not decrypt with the key.
//
// It gives the whole answer : `Success`, `StatusCode`, `Data`, `Errors`… The errors of the API are in it : the
// error it returns is nil for them.
func (m *SystemFull) Decrypt(data string) (ApiResponse[any], error) {
	answered, err := m.run.full("system.decrypt", given(data))
	if err != nil {
		return ApiResponse[any]{}, err
	}
	return apiResponseOf(answered, asAny), nil
}

// DecryptWith : decrypt with the algorithm and the key given, in place of the ones of your secret.
//
// It gives the whole answer : `Success`, `StatusCode`, `Data`, `Errors`… The errors of the API are in it : the
// error it returns is nil for them.
func (m *SystemFull) DecryptWith(data string, algorithm string, pass ...string) (ApiResponse[any], error) {
	answered, err := m.run.full("system.decrypt", given(data, algorithm, first(pass)))
	if err != nil {
		return ApiResponse[any]{}, err
	}
	return apiResponseOf(answered, asAny), nil
}

// Hash : hashes any value (SHA256, with `common.nonce` of your secret, else `common.secret`) : the same value
// always gives the same hex string, the one a field with `conversions: { hashing: true }` stores. Compare hashes,
// not values.
//
// It gives the whole answer : `Success`, `StatusCode`, `Data`, `Errors`… The errors of the API are in it : the
// error it returns is nil for them.
func (m *SystemFull) Hash(data any) (ApiResponse[string], error) {
	answered, err := m.run.full("system.hash", given(data))
	if err != nil {
		return ApiResponse[string]{}, err
	}
	return apiResponseOf(answered, asString), nil
}

// GetSecret : reads your secret : `name` is a path with dots ('stripe.apiKey', 'common.connectionString.mysql_8'),
// a path to an object gives the object, and an array of paths gives an array of values. `fromSecretName` reads
// another secret of your account than the default one. A name your default secret has no value for is read from the
// environment : the variables the server lists in `am__secretsFromEnvironment`, and for a project moved from
// Supabase the secrets of its Edge Functions. The page Secrets shows them as read-only cards.
//
// It gives the whole answer : `Success`, `StatusCode`, `Data`, `Errors`… The errors of the API are in it : the
// error it returns is nil for them.
func (m *SystemFull) GetSecret(name string, fromSecretName ...string) (ApiResponse[any], error) {
	answered, err := m.run.full("system.getSecret", given(name, first(fromSecretName)))
	if err != nil {
		return ApiResponse[any]{}, err
	}
	return apiResponseOf(answered, asAny), nil
}

// GetSecrets : getSecret for several paths : their values, in the same order.
//
// It gives the whole answer : `Success`, `StatusCode`, `Data`, `Errors`… The errors of the API are in it : the
// error it returns is nil for them.
func (m *SystemFull) GetSecrets(names []string, fromSecretName ...string) (ApiResponse[[]any], error) {
	answered, err := m.run.full("system.getSecret", given(names, first(fromSecretName)))
	if err != nil {
		return ApiResponse[[]any]{}, err
	}
	return apiResponseOf(answered, asList), nil
}

// CallExternalApi : calls an HTTP API from the server : `{ url, method, headers, queryParams, body, timeout }`.
// Returns its answer `{ statusCode, ok, headers, body }`, the body parsed when it is JSON. `bodyType` sends a form,
// files or bytes, `auth` says who asks, `responseType` and `download` say how the answer is given,
// `followRedirects`, `retry`, `throwOnError` and `allowFailure` what happens on the way.
//
// It gives the whole answer : `Success`, `StatusCode`, `Data`, `Errors`… The errors of the API are in it : the
// error it returns is nil for them.
func (m *SystemFull) CallExternalApi(data CallExternalApi) (ApiResponse[ExternalApiResponse], error) {
	answered, err := m.run.full("system.callExternalApi", given(data))
	if err != nil {
		return ApiResponse[ExternalApiResponse]{}, err
	}
	return apiResponseOf(answered, externalApiResponseOf), nil
}

// CallExternalApis : several calls : a list runs them one after the other, `{ type: 'parallel', data: [...] }` at
// once, and groups nest. `id` names a call, `preProcess` and `postProcess` copy values between calls. Gives a list
// of answers, nested like the calls.
//
// It gives the whole answer : `Success`, `StatusCode`, `Data`, `Errors`… The errors of the API are in it : the
// error it returns is nil for them.
func (m *SystemFull) CallExternalApis(data any) (ApiResponse[[]any], error) {
	answered, err := m.run.full("system.callExternalApi", given(data))
	if err != nil {
		return ApiResponse[[]any]{}, err
	}
	return apiResponseOf(answered, asList), nil
}

// GetToken : A token : of an API user (`{ u, p }`, without name), of a person with the `name` of a DB token
// generator (`{ name, u, p }`), or a new one from a `refresh_token`. Returns `{ token, refresh_token, expires_in
// }`.
//
// It gives the whole answer : `Success`, `StatusCode`, `Data`, `Errors`… The errors of the API are in it : the
// error it returns is nil for them.
func (m *SystemFull) GetToken(data GetToken) (ApiResponse[TokenResponse], error) {
	answered, err := m.run.full("system.getToken", given(data))
	if err != nil {
		return ApiResponse[TokenResponse]{}, err
	}
	return apiResponseOf(answered, tokenResponseOf), nil
}

// GetTokens : several tokens in one call : the answers in the same order.
//
// It gives the whole answer : `Success`, `StatusCode`, `Data`, `Errors`… The errors of the API are in it : the
// error it returns is nil for them.
func (m *SystemFull) GetTokens(data []GetToken) (ApiResponse[[]TokenResponse], error) {
	answered, err := m.run.full("system.getToken", given(data))
	if err != nil {
		return ApiResponse[[]TokenResponse]{}, err
	}
	return apiResponseOf(answered, tokenResponseListOf), nil
}

// ExecuteQuery : runs a query of your own on an instance : SQL text on SQL databases, a command object on MongoDB
// (`{ dbStats: 1 }`). Returns what the driver returns, the rows for a SELECT. `database` : required on MongoDB and
// PostgreSQL.
//
// It gives the whole answer : `Success`, `StatusCode`, `Data`, `Errors`… The errors of the API are in it : the
// error it returns is nil for them.
func (m *SystemFull) ExecuteQuery(query ExecuteQuery) (ApiResponse[any], error) {
	answered, err := m.run.full("system.executeQuery", given(query))
	if err != nil {
		return ApiResponse[any]{}, err
	}
	return apiResponseOf(answered, asAny), nil
}

// GetTableMeta : the columns of a table as the database sees them : name, path, type... On MongoDB, sampled from
// the documents. Handy in a migration which adds a column once.
//
// It gives the whole answer : `Success`, `StatusCode`, `Data`, `Errors`… The errors of the API are in it : the
// error it returns is nil for them.
func (m *SystemFull) GetTableMeta(data GetTableMeta) (ApiResponse[[]TableMetaField], error) {
	answered, err := m.run.full("system.getTableMeta", given(data))
	if err != nil {
		return ApiResponse[[]TableMetaField]{}, err
	}
	return apiResponseOf(answered, tableMetaFieldListOf), nil
}

// GetTableMetas : getTableMeta for several tables : one list of columns per table, in the same order.
//
// It gives the whole answer : `Success`, `StatusCode`, `Data`, `Errors`… The errors of the API are in it : the
// error it returns is nil for them.
func (m *SystemFull) GetTableMetas(data []GetTableMeta) (ApiResponse[[][]TableMetaField], error) {
	answered, err := m.run.full("system.getTableMeta", given(data))
	if err != nil {
		return ApiResponse[[][]TableMetaField]{}, err
	}
	return apiResponseOf(answered, tableMetaFieldListListOf), nil
}

// CreateIndexes : creates indexes on your tables and collections, on any of your databases, in one call. With
// ifNotExists (the default) an index that is there already, by name or by the same fields, is reported as EXISTS
// and left alone, so the call can run again and again : a migration script can rely on it.
//
// It gives the whole answer : `Success`, `StatusCode`, `Data`, `Errors`… The errors of the API are in it : the
// error it returns is nil for them.
func (m *SystemFull) CreateIndexes(data CreateIndexes) (ApiResponse[[]IndexOperationResult], error) {
	answered, err := m.run.full("system.createIndexes", given(data))
	if err != nil {
		return ApiResponse[[]IndexOperationResult]{}, err
	}
	return apiResponseOf(answered, indexOperationResultListOf), nil
}

// DropIndexes : drops indexes by name. With ifExists (the default) a missing index is reported as NOT_FOUND, not as
// an error.
//
// It gives the whole answer : `Success`, `StatusCode`, `Data`, `Errors`… The errors of the API are in it : the
// error it returns is nil for them.
func (m *SystemFull) DropIndexes(data DropIndexes) (ApiResponse[[]IndexOperationResult], error) {
	answered, err := m.run.full("system.dropIndexes", given(data))
	if err != nil {
		return ApiResponse[[]IndexOperationResult]{}, err
	}
	return apiResponseOf(answered, indexOperationResultListOf), nil
}

// DropIndexesOfMany : dropIndexes for several tables in one call.
//
// It gives the whole answer : `Success`, `StatusCode`, `Data`, `Errors`… The errors of the API are in it : the
// error it returns is nil for them.
func (m *SystemFull) DropIndexesOfMany(data []DropIndexes) (ApiResponse[[]IndexOperationResult], error) {
	answered, err := m.run.full("system.dropIndexes", given(data))
	if err != nil {
		return ApiResponse[[]IndexOperationResult]{}, err
	}
	return apiResponseOf(answered, indexOperationResultListOf), nil
}

// GetIndexes : the indexes of a table or collection : name, fields with their order, unique.
//
// It gives the whole answer : `Success`, `StatusCode`, `Data`, `Errors`… The errors of the API are in it : the
// error it returns is nil for them.
func (m *SystemFull) GetIndexes(data GetIndexes) (ApiResponse[[]IndexInfo], error) {
	answered, err := m.run.full("system.getIndexes", given(data))
	if err != nil {
		return ApiResponse[[]IndexInfo]{}, err
	}
	return apiResponseOf(answered, indexInfoListOf), nil
}

// GetIndexesOfMany : the indexes of several tables : one list per table, in the same order.
//
// It gives the whole answer : `Success`, `StatusCode`, `Data`, `Errors`… The errors of the API are in it : the
// error it returns is nil for them.
func (m *SystemFull) GetIndexesOfMany(data []GetIndexes) (ApiResponse[[][]IndexInfo], error) {
	answered, err := m.run.full("system.getIndexes", given(data))
	if err != nil {
		return ApiResponse[[][]IndexInfo]{}, err
	}
	return apiResponseOf(answered, indexInfoListListOf), nil
}

// ApplyRecordedChanges : makes the changes the panel recorded into a migration script, in order, and is safe to run
// again and again : what a change makes and is there already is left as it is (ALREADY_APPLIED), what it made
// before and is missing (a table removed by hand) is made again (APPLIED), the rest runs once per server. The first
// which fails throws. Any code can call it : a migration script, a custom API, a scheduler, code sent from the API
// Testing page.
//
// It gives the whole answer : `Success`, `StatusCode`, `Data`, `Errors`… The errors of the API are in it : the
// error it returns is nil for them.
func (m *SystemFull) ApplyRecordedChanges(data ApplyRecordedChanges) (ApiResponse[[]RecordedChangeResult], error) {
	answered, err := m.run.full("system.applyRecordedChanges", given(data))
	if err != nil {
		return ApiResponse[[]RecordedChangeResult]{}, err
	}
	return apiResponseOf(answered, recordedChangeResultListOf), nil
}

// GetLock : takes a lock shared by every run of your code, on every server and in every runner : one run at a time
// does what it guards (or `maxHolders` runs). Give a name, or `{ name, ttlSeconds, waitSeconds, tries,
// retryDelayMs, maxHolders }`. While others hold it the answer is `acquired: false` at once, unless the call waits
// for it. The lock frees itself after ttlSeconds (60 by default) : a run which crashes never blocks the others.
// Code only : no system API answers it over HTTP.
//
// It gives the whole answer : `Success`, `StatusCode`, `Data`, `Errors`… The errors of the API are in it : the
// error it returns is nil for them.
func (m *SystemFull) GetLock(data GetLock) (ApiResponse[Lock], error) {
	answered, err := m.run.full("system.getLock", given(data))
	if err != nil {
		return ApiResponse[Lock]{}, err
	}
	return apiResponseOf(answered, lockOf), nil
}

// ReleaseLock : releases a lock getLock gave you : a run which waits for it gets it at once. `true` when your code
// held it until now, `false` when its hold had ended (its ttlSeconds were over : others may have held it
// meanwhile). Give the lock, or its token ; a lock which was not taken releases nothing (`false`). Code only, as
// getLock.
//
// It gives the whole answer : `Success`, `StatusCode`, `Data`, `Errors`… The errors of the API are in it : the
// error it returns is nil for them.
func (m *SystemFull) ReleaseLock(token string) (ApiResponse[bool], error) {
	answered, err := m.run.full("system.releaseLock", given(token))
	if err != nil {
		return ApiResponse[bool]{}, err
	}
	return apiResponseOf(answered, asBool), nil
}

// VerifySignature : whether what a caller sent was signed with a secret only you two know : the webhooks of Stripe,
// GitHub, Shopify. The comparison takes as long for a wrong signature as for a right one, so nobody finds the right
// one by its time. `true` or `false`, never an error for a wrong signature. Without `payload` the `signature` is
// compared with the secret itself : a shared key. Code only : no system API answers it over HTTP.
//
// It gives the whole answer : `Success`, `StatusCode`, `Data`, `Errors`… The errors of the API are in it : the
// error it returns is nil for them.
func (m *SystemFull) VerifySignature(data VerifySignature) (ApiResponse[bool], error) {
	answered, err := m.run.full("system.verifySignature", given(data))
	if err != nil {
		return ApiResponse[bool]{}, err
	}
	return apiResponseOf(answered, asBool), nil
}

// EmitEvent : emits an event of your account : its listeners run with `eventData` (their `g.req.eventData`), every
// one of them or only the ones named in `executeListeners`. Returns the event with `outputArr`, what each listener
// returned.
//
// It gives the whole answer : `Success`, `StatusCode`, `Data`, `Errors`… The errors of the API are in it : the
// error it returns is nil for them.
func (m *SystemFull) EmitEvent(eventName string, eventData any, executeListeners ...string) (ApiResponse[EmittedEvent], error) {
	answered, err := m.run.full("system.emitEvent", given(eventName, eventData, listed(executeListeners)))
	if err != nil {
		return ApiResponse[EmittedEvent]{}, err
	}
	return apiResponseOf(answered, emittedEventOf), nil
}

// EmitEventWS : sends `eventData` to the clients subscribed to this WebSocket event of your account. Returns how
// many subscriptions it reached.
//
// It gives the whole answer : `Success`, `StatusCode`, `Data`, `Errors`… The errors of the API are in it : the
// error it returns is nil for them.
func (m *SystemFull) EmitEventWS(eventName string, eventData ...any) (ApiResponse[int], error) {
	answered, err := m.run.full("system.emitEventWS", given(eventName, first(eventData)))
	if err != nil {
		return ApiResponse[int]{}, err
	}
	return apiResponseOf(answered, asInt), nil
}

// IsValidDataForTable : runs the schema of a table on `data` without writing anything : the errors a save would
// give (`sendingTo: 'UPDATE'` : an update by id, only the fields present are checked). `[]` when the data is fine ;
// an array of data gives one list per object.
//
// It gives the whole answer : `Success`, `StatusCode`, `Data`, `Errors`… The errors of the API are in it : the
// error it returns is nil for them.
func (m *SystemFull) IsValidDataForTable(data IsValidDataForTable) (ApiResponse[[]ResponseError], error) {
	answered, err := m.run.full("system.isValidDataForTable", given(data))
	if err != nil {
		return ApiResponse[[]ResponseError]{}, err
	}
	return apiResponseOf(answered, responseErrorListOf), nil
}

// IsValidDataForTables : several checks : one list of errors per item, in the same order.
//
// It gives the whole answer : `Success`, `StatusCode`, `Data`, `Errors`… The errors of the API are in it : the
// error it returns is nil for them.
func (m *SystemFull) IsValidDataForTables(data []IsValidDataForTable) (ApiResponse[[][]ResponseError], error) {
	answered, err := m.run.full("system.isValidDataForTable", given(data))
	if err != nil {
		return ApiResponse[[][]ResponseError]{}, err
	}
	return apiResponseOf(answered, responseErrorListListOf), nil
}

// IsValidDataForCustomAPI : checks `data` against the body (`type: 'BODY'`) or query params (`'QUERY_PARAMS'`)
// schema of a custom API, without calling it. `[]` when fine.
//
// It gives the whole answer : `Success`, `StatusCode`, `Data`, `Errors`… The errors of the API are in it : the
// error it returns is nil for them.
func (m *SystemFull) IsValidDataForCustomAPI(data IsValidDataForCustomAPI) (ApiResponse[[]ResponseError], error) {
	answered, err := m.run.full("system.isValidDataForCustomAPI", given(data))
	if err != nil {
		return ApiResponse[[]ResponseError]{}, err
	}
	return apiResponseOf(answered, responseErrorListOf), nil
}

// IsValidDataForCustomAPIs : several checks : one list of errors per item, in the same order.
//
// It gives the whole answer : `Success`, `StatusCode`, `Data`, `Errors`… The errors of the API are in it : the
// error it returns is nil for them.
func (m *SystemFull) IsValidDataForCustomAPIs(data []IsValidDataForCustomAPI) (ApiResponse[[][]ResponseError], error) {
	answered, err := m.run.full("system.isValidDataForCustomAPI", given(data))
	if err != nil {
		return ApiResponse[[][]ResponseError]{}, err
	}
	return apiResponseOf(answered, responseErrorListListOf), nil
}

// IsValidConnectionString : opens a connection with this connection string and closes it : `{ success: true, data:
// true }` when the database answers, else `{ success: false, data: false, error }`. An array gives an array.
//
// It gives the whole answer : `Success`, `StatusCode`, `Data`, `Errors`… The errors of the API are in it : the
// error it returns is nil for them.
func (m *SystemFull) IsValidConnectionString(data IsValidConnectionString) (ApiResponse[Checked], error) {
	answered, err := m.run.full("system.isValidConnectionString", given(data))
	if err != nil {
		return ApiResponse[Checked]{}, err
	}
	return apiResponseOf(answered, checkedOf), nil
}

// IsValidConnectionStrings : isValidConnectionString for several connection strings : one answer per item, in the
// same order.
//
// It gives the whole answer : `Success`, `StatusCode`, `Data`, `Errors`… The errors of the API are in it : the
// error it returns is nil for them.
func (m *SystemFull) IsValidConnectionStrings(data []IsValidConnectionString) (ApiResponse[[]Checked], error) {
	answered, err := m.run.full("system.isValidConnectionString", given(data))
	if err != nil {
		return ApiResponse[[]Checked]{}, err
	}
	return apiResponseOf(answered, checkedListOf), nil
}

// GetKey : the value of a key, a string (an object you stored is its text of JSON), `null` when it is not there.
func (m *Cache) GetKey(name string) (*string, error) {
	answered, err := m.run.call("cache.getKey", given(name))
	return read(answered, err, maybe(asString))
}

// GetKeys : the values of several keys, in the same order : nothing for a key which is not there.
func (m *Cache) GetKeys(names []string) ([]any, error) {
	answered, err := m.run.call("cache.getKey", given(names))
	return read(answered, err, asList)
}

// SetKey : writes a key : the value is a string (an object as its text of JSON), `ttlSeconds` the seconds before it
// expires. Returns the answer of Redis.
func (m *Cache) SetKey(name string, value string, ttlSeconds ...int) (any, error) {
	answered, err := m.run.call("cache.setKey", given(name, value, first(ttlSeconds)))
	return read(answered, err, asAny)
}

// SetKeys : writes several keys : each with its `key`, its `value`, its `ttl` in seconds, and `NX` (only when the
// key does not exist yet) together with a ttl.
func (m *Cache) SetKeys(items []SetKey) (any, error) {
	answered, err := m.run.call("cache.setKey", given(items))
	return read(answered, err, asAny)
}

// RemoveKey : removes keys. No wildcards. Returns true.
func (m *Cache) RemoveKey(name string) (bool, error) {
	answered, err := m.run.call("cache.removeKey", given(name))
	return read(answered, err, asBool)
}

// RemoveKeys : removes several keys. No wildcards. Gives true.
func (m *Cache) RemoveKeys(names []string) (bool, error) {
	answered, err := m.run.call("cache.removeKey", given(names))
	return read(answered, err, asBool)
}

// ResetCacheDB : removes the cached answers of the APIs of a table, of a database (no collection) or of an instance
// (no database). Returns how many were removed, -1 for an unknown instance ; an array gives an array.
func (m *Cache) ResetCacheDB(params ResetCacheDB) (int, error) {
	answered, err := m.run.call("cache.resetCacheDB", given(params))
	return read(answered, err, asInt)
}

// ResetCacheDBs : resetCacheDB for several tables : how many answers were removed for each, in the same order.
func (m *Cache) ResetCacheDBs(params []ResetCacheDB) ([]int, error) {
	answered, err := m.run.call("cache.resetCacheDB", given(params))
	return read(answered, err, asInts)
}

// ResetCacheCustomApis : removes the cached answers of a custom API, by the name of its settings. Returns how many
// were removed, -1 for an unknown name.
func (m *Cache) ResetCacheCustomApis(name string) (int, error) {
	answered, err := m.run.call("cache.resetCacheCustomApis", given(name))
	return read(answered, err, asInt)
}

// ResetCacheSystemApis : removes the cached answers of a system API, by its name. Returns how many were removed, -1
// for an unknown name.
func (m *Cache) ResetCacheSystemApis(name string) (int, error) {
	answered, err := m.run.call("cache.resetCacheSystemApis", given(name))
	return read(answered, err, asInt)
}

// GetKey : the value of a key, a string (an object you stored is its text of JSON), `null` when it is not there.
//
// It gives the whole answer : `Success`, `StatusCode`, `Data`, `Errors`… The errors of the API are in it : the
// error it returns is nil for them.
func (m *CacheFull) GetKey(name string) (ApiResponse[*string], error) {
	answered, err := m.run.full("cache.getKey", given(name))
	if err != nil {
		return ApiResponse[*string]{}, err
	}
	return apiResponseOf(answered, maybe(asString)), nil
}

// GetKeys : the values of several keys, in the same order : nothing for a key which is not there.
//
// It gives the whole answer : `Success`, `StatusCode`, `Data`, `Errors`… The errors of the API are in it : the
// error it returns is nil for them.
func (m *CacheFull) GetKeys(names []string) (ApiResponse[[]any], error) {
	answered, err := m.run.full("cache.getKey", given(names))
	if err != nil {
		return ApiResponse[[]any]{}, err
	}
	return apiResponseOf(answered, asList), nil
}

// SetKey : writes a key : the value is a string (an object as its text of JSON), `ttlSeconds` the seconds before it
// expires. Returns the answer of Redis.
//
// It gives the whole answer : `Success`, `StatusCode`, `Data`, `Errors`… The errors of the API are in it : the
// error it returns is nil for them.
func (m *CacheFull) SetKey(name string, value string, ttlSeconds ...int) (ApiResponse[any], error) {
	answered, err := m.run.full("cache.setKey", given(name, value, first(ttlSeconds)))
	if err != nil {
		return ApiResponse[any]{}, err
	}
	return apiResponseOf(answered, asAny), nil
}

// RemoveKey : removes keys. No wildcards. Returns true.
//
// It gives the whole answer : `Success`, `StatusCode`, `Data`, `Errors`… The errors of the API are in it : the
// error it returns is nil for them.
func (m *CacheFull) RemoveKey(name string) (ApiResponse[bool], error) {
	answered, err := m.run.full("cache.removeKey", given(name))
	if err != nil {
		return ApiResponse[bool]{}, err
	}
	return apiResponseOf(answered, asBool), nil
}

// RemoveKeys : removes several keys. No wildcards. Gives true.
//
// It gives the whole answer : `Success`, `StatusCode`, `Data`, `Errors`… The errors of the API are in it : the
// error it returns is nil for them.
func (m *CacheFull) RemoveKeys(names []string) (ApiResponse[bool], error) {
	answered, err := m.run.full("cache.removeKey", given(names))
	if err != nil {
		return ApiResponse[bool]{}, err
	}
	return apiResponseOf(answered, asBool), nil
}

// ResetCacheDB : removes the cached answers of the APIs of a table, of a database (no collection) or of an instance
// (no database). Returns how many were removed, -1 for an unknown instance ; an array gives an array.
//
// It gives the whole answer : `Success`, `StatusCode`, `Data`, `Errors`… The errors of the API are in it : the
// error it returns is nil for them.
func (m *CacheFull) ResetCacheDB(params ResetCacheDB) (ApiResponse[int], error) {
	answered, err := m.run.full("cache.resetCacheDB", given(params))
	if err != nil {
		return ApiResponse[int]{}, err
	}
	return apiResponseOf(answered, asInt), nil
}

// ResetCacheDBs : resetCacheDB for several tables : how many answers were removed for each, in the same order.
//
// It gives the whole answer : `Success`, `StatusCode`, `Data`, `Errors`… The errors of the API are in it : the
// error it returns is nil for them.
func (m *CacheFull) ResetCacheDBs(params []ResetCacheDB) (ApiResponse[[]int], error) {
	answered, err := m.run.full("cache.resetCacheDB", given(params))
	if err != nil {
		return ApiResponse[[]int]{}, err
	}
	return apiResponseOf(answered, asInts), nil
}

// ResetCacheCustomApis : removes the cached answers of a custom API, by the name of its settings. Returns how many
// were removed, -1 for an unknown name.
//
// It gives the whole answer : `Success`, `StatusCode`, `Data`, `Errors`… The errors of the API are in it : the
// error it returns is nil for them.
func (m *CacheFull) ResetCacheCustomApis(name string) (ApiResponse[int], error) {
	answered, err := m.run.full("cache.resetCacheCustomApis", given(name))
	if err != nil {
		return ApiResponse[int]{}, err
	}
	return apiResponseOf(answered, asInt), nil
}

// ResetCacheSystemApis : removes the cached answers of a system API, by its name. Returns how many were removed, -1
// for an unknown name.
//
// It gives the whole answer : `Success`, `StatusCode`, `Data`, `Errors`… The errors of the API are in it : the
// error it returns is nil for them.
func (m *CacheFull) ResetCacheSystemApis(name string) (ApiResponse[int], error) {
	answered, err := m.run.full("cache.resetCacheSystemApis", given(name))
	if err != nil {
		return ApiResponse[int]{}, err
	}
	return apiResponseOf(answered, asInt), nil
}

// RunCustomApi : runs a custom API of this account here, in the process of the test, with the mocks of the test in
// effect for every `g.sys` call the API makes. Returns what the API returned. The errors it throws are thrown here.
// The pre and post hooks of the API are not run : this is the code of the API alone. With `getFullResponse` true :
// `{ data, statusCode, headers, logs, warnings, shared }`.
func (m *TestCalls) RunCustomApi(options RunCustomApi) (any, error) {
	answered, err := m.run.call("test.runCustomApi", given(options))
	return read(answered, err, asAny)
}

// RunCustomApiFull : runCustomApi with the whole answer of the API : its `data`, `statusCode`, `headers`, `logs`,
// `warnings` and `shared`.
func (m *TestCalls) RunCustomApiFull(options RunCustomApi) (RunCustomApiResponse, error) {
	answered, err := m.run.call("test.runCustomApi", given(options, true))
	return read(answered, err, runCustomApiResponseOf)
}

// Mock : adds one or more mocks for the rest of the small test. They win over the mocks of the test case document.
// A mock answers with a value, with errors (`error`), or with a function of the arguments of the call, as many
// times as it says (`times`).
func (m *TestCalls) Mock(mock Mock) error {
	_, err := m.run.call("test.mock", given(mock))
	return err
}

// Mocks : adds several mocks for the rest of the small test.
func (m *TestCalls) Mocks(mocks []Mock) error {
	_, err := m.run.call("test.mock", given(mocks))
	return err
}

// ClearMocks : removes the mocks of `method` for the rest of the small test, or every mock when no method is given.
func (m *TestCalls) ClearMocks(method ...string) error {
	_, err := m.run.call("test.clearMocks", given(first(method)))
	return err
}

// Calls : the calls the mocks answered so far in this small test, optionally only those of `method`.
func (m *TestCalls) Calls(method ...string) ([]MockCall, error) {
	answered, err := m.run.call("test.calls", given(first(method)))
	return read(answered, err, mockCallListOf)
}
