<?php

use Illuminate\Database\Migrations\Migration;
use Illuminate\Database\Schema\Blueprint;
use Illuminate\Support\Facades\Schema;

return new class extends Migration
{
    public function up(): void
    {
        Schema::create('releases', function (Blueprint $table) {
            $table->id();
            $table->string('app');
            $table->string('platform', 16);
            $table->string('channel', 32)->default('stable');
            $table->string('version', 32);
            $table->unsignedInteger('min_native')->default(0);
            $table->char('sha256', 64);
            $table->unsignedBigInteger('size');
            $table->boolean('mandatory')->default(false);
            $table->string('notes', 500)->nullable();
            $table->timestamp('published_at');
            $table->timestamps();

            $table->unique(['app', 'platform', 'channel', 'version']);
            $table->index(['app', 'platform', 'channel']);
        });
    }

    public function down(): void
    {
        Schema::dropIfExists('releases');
    }
};
