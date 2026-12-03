// Official Laravel for Go (go.laravel.com) without request logging.
package main

import (
	"context"
	"errors"
	"log"
	"log/slog"
	"net/http"
	"strconv"

	laravel "go.laravel.com"
	"go.laravel.com/config"
	"go.laravel.com/middleware"
	"go.laravel.com/routing"
	"go.laravel.com/web"

	"github.com/mochavin/go-framework-bench/internal/app"
)

func newFramework(a *app.App) (*laravel.App, error) {
	return laravel.New(laravel.Options{
		Logger: slog.New(slog.DiscardHandler),
		Middleware: func(m *laravel.Middleware, _ *config.Config) {
			m.Replace(middleware.TrustHosts{Hosts: []string{"*"}})
		},
		Routes: laravel.Routes{
			API: func(route *routing.Router, _ *config.Config) {
				route.Get("/health", func(r *web.Request) *web.Response {
					return web.JSON(a.Health())
				})
				route.Get("/posts", func(r *web.Request) *web.Response {
					posts, err := a.LatestPosts(r)
					if err != nil {
						return web.JSON(app.ServerErrorBody).WithStatus(http.StatusInternalServerError)
					}
					return web.JSON(app.ListBody(posts))
				})
				route.Get("/posts/{id}", func(r *web.Request) *web.Response {
					id, err := strconv.ParseInt(r.PathValue("id"), 10, 64)
					if err != nil {
						return web.JSON(app.NotFoundBody).WithStatus(http.StatusNotFound)
					}
					p, err := a.FindPost(r, id)
					switch {
					case errors.Is(err, app.ErrNotFound):
						return web.JSON(app.NotFoundBody).WithStatus(http.StatusNotFound)
					case err != nil:
						return web.JSON(app.ServerErrorBody).WithStatus(http.StatusInternalServerError)
					default:
						return web.JSON(app.PostBody(p))
					}
				})
				route.Post("/posts", func(r *web.Request) *web.Response {
					in, err := r.Bind[app.PostInput]()
					if err != nil {
						return web.JSON(app.InvalidJSONBody).WithStatus(http.StatusBadRequest)
					}
					if errs := app.Validate(in); errs != nil {
						return web.JSON(errs).WithStatus(http.StatusUnprocessableEntity)
					}
					p, err := a.CreatePost(r, *in.Title, *in.Body)
					if err != nil {
						return web.JSON(app.ServerErrorBody).WithStatus(http.StatusInternalServerError)
					}
					return web.Created(app.PostBody(p))
				})
				route.Get("/heavy", func(r *web.Request) *web.Response {
					return web.JSON(app.Heavy())
				})
			},
		},
	})
}

func main() {
	a := app.New("laravel-go")

	framework, err := newFramework(a)
	if err != nil {
		log.Fatalf("laravel: %v", err)
	}
	defer framework.Close()

	log.Printf("laravel-go listening on %s", a.Addr)
	log.Fatal(framework.Serve(context.Background(), a.Addr))
}
