package main

import (
	"encoding/json"
	"net/http"
	"net/http/httptest"
	"strings"
	"testing"

	"github.com/mochavin/go-framework-bench/internal/app"
)

func TestRoutesWithoutDB(t *testing.T) {
	a := &app.App{Runtime: "laravel-go", Addr: ":8000"}
	fw, err := newFramework(a)
	if err != nil {
		t.Fatalf("newFramework: %v", err)
	}
	defer fw.Close()

	// 1. /api/health
	rec := httptest.NewRecorder()
	req := httptest.NewRequest(http.MethodGet, "/api/health", nil)
	fw.ServeHTTP(rec, req)
	if rec.Code != http.StatusOK {
		t.Fatalf("health status = %d, body = %s", rec.Code, rec.Body.String())
	}
	var health map[string]any
	if err := json.Unmarshal(rec.Body.Bytes(), &health); err != nil || health["status"] != "ok" || health["runtime"] != "laravel-go" {
		t.Fatalf("unexpected health body: %s", rec.Body.String())
	}

	// 2. /api/heavy
	rec = httptest.NewRecorder()
	req = httptest.NewRequest(http.MethodGet, "/api/heavy", nil)
	fw.ServeHTTP(rec, req)
	if rec.Code != http.StatusOK {
		t.Fatalf("heavy status = %d, body = %s", rec.Code, rec.Body.String())
	}
	var heavy map[string]any
	if err := json.Unmarshal(rec.Body.Bytes(), &heavy); err != nil || heavy["fibonacci_30"] != float64(832040) {
		t.Fatalf("unexpected heavy body: %s", rec.Body.String())
	}

	// 3. /api/posts/abc -> 404
	rec = httptest.NewRecorder()
	req = httptest.NewRequest(http.MethodGet, "/api/posts/abc", nil)
	fw.ServeHTTP(rec, req)
	if rec.Code != http.StatusNotFound {
		t.Fatalf("invalid id status = %d, body = %s", rec.Code, rec.Body.String())
	}

	// 4. POST /api/posts invalid JSON -> 400
	rec = httptest.NewRecorder()
	req = httptest.NewRequest(http.MethodPost, "/api/posts", strings.NewReader("{bad"))
	req.Header.Set("Content-Type", "application/json")
	fw.ServeHTTP(rec, req)
	if rec.Code != http.StatusBadRequest {
		t.Fatalf("invalid json status = %d, body = %s", rec.Code, rec.Body.String())
	}

	// 5. POST /api/posts missing fields -> 422
	rec = httptest.NewRecorder()
	req = httptest.NewRequest(http.MethodPost, "/api/posts", strings.NewReader(`{"title":""}`))
	req.Header.Set("Content-Type", "application/json")
	fw.ServeHTTP(rec, req)
	if rec.Code != http.StatusUnprocessableEntity {
		t.Fatalf("validation status = %d, body = %s", rec.Code, rec.Body.String())
	}
}
